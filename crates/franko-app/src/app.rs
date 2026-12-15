//! Zustand, Nachrichten und Ablauf der Anwendung (Iced-Daemon mit mehreren Fenstern).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use franko_core::account::{AccountId, Protocol};
use franko_core::secret::Secret;
use franko_core::settings::{ColorScheme, Mode, Settings};
use franko_imap::sync::{Attention, EngineCommand, EngineConfig, EngineHandle, Event};
use franko_secrets::{MemoryStore, SecretKey, SecretStore, StoreKind};
use franko_store::{Folder, Store};
use iced::keyboard::{self, Key, Modifiers};
use iced::{Element, Size, Subscription, Task, Theme, window};

use crate::settings_file;
use crate::sync::{self as engines, CacheLocation, SyncStatus, SyncUpdate};
use crate::theme::{Palettes, Tokens};
use crate::ui::passwords_window::{PasswordEntry, PasswordPrompt, PromptKind};
use crate::ui::{self, Ui};
use crate::wizard::{self, Wizard, WizardMessage};

/// Welche Art Fenster eine Fenster-ID ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Main,
    Settings,
    AccountWizard,
    Passwords,
}

/// Der geöffnete Speicher für Passwörter.
#[derive(Debug, Clone)]
pub struct SecretsReady {
    pub store: Arc<dyn SecretStore>,
    /// Grund, falls nur der Arbeitsspeicher zur Verfügung steht.
    pub problem: Option<String>,
}

/// Nachrichten der Oberfläche.
#[derive(Debug, Clone)]
pub enum Message {
    /// Das System meldet hell oder dunkel (beim Start und bei jeder Umschaltung).
    SystemTheme(iced::theme::Mode),
    WindowOpened(window::Id, WindowKind),
    WindowClosed(window::Id),
    OpenSettings,
    ColorSchemeSelected(ColorScheme),
    /// Schlüsselbund geöffnet (oder Ausweichen auf den Arbeitsspeicher).
    SecretsReady(SecretsReady),
    OpenAccountWizard,
    Wizard(WizardMessage),
    PasswordEdited(usize, String),
    PasswordsSubmit,
    /// Passwort gespeichert (nach „Anmeldung abgelehnt“); geht danach an die Engine.
    PasswordStored(AccountId, Secret, Result<(), String>),
    /// Passwort eines Kontos „Anmeldung abgelehnt“ neu eingeben.
    AskPassword(AccountId),
    /// Cache geöffnet (oder nicht).
    StoreReady(Result<Arc<Store>, String>),
    FoldersLoaded(AccountId, Result<Vec<Folder>, String>),
    PasswordLoaded(AccountId, Result<Option<Secret>, String>),
    /// Meldung einer Sync-Engine.
    Sync(AccountId, SyncUpdate),
    /// Erstes gezeichnetes Bild (für die Startzeit-Messung).
    Frame,
    Noop,
}

/// Alles, was zum Start gebraucht wird.
#[derive(Debug, Clone)]
pub struct BootConfig {
    pub tokens: Tokens,
    pub settings: Settings,
    /// Wohin Einstellungen gespeichert werden; `None` = nie speichern (Tests, neuere Datei).
    pub settings_path: Option<PathBuf>,
    /// Zeitpunkt des Programmstarts.
    pub started: Instant,
    /// Nach dem ersten Bild Startzeit ausgeben und beenden (`FRANKO_STARTUP_PROBE=1`).
    pub startup_probe: bool,
    /// Passwortspeicher; `None` = beim Start den Schlüsselbund des Systems öffnen.
    pub secrets: Option<Arc<dyn SecretStore>>,
    /// Wo der Cache liegt (oder: kein Abgleich).
    pub cache: CacheLocation,
}

/// Der Anwendungszustand.
pub struct Franko {
    tokens: Tokens,
    palettes: Palettes,
    themes: (Theme, Theme),
    pub settings: Settings,
    settings_path: Option<PathBuf>,
    pub system_mode: Option<Mode>,
    windows: BTreeMap<window::Id, WindowKind>,
    started: Instant,
    first_frame_seen: bool,
    startup_probe: bool,
    secrets: Option<Arc<dyn SecretStore>>,
    /// Hinweis in der Ordnerleiste, wenn kein Schlüsselbund verfügbar ist.
    secrets_note: Option<String>,
    pub wizard: Option<Wizard>,
    pub passwords: Option<PasswordPrompt>,
    cache: CacheLocation,
    store: Option<Arc<Store>>,
    /// Hinweis, wenn der Cache nicht geöffnet werden konnte.
    cache_note: Option<String>,
    engines: BTreeMap<AccountId, EngineHandle>,
    /// Konten, deren Engine gerade startet (Passwort wird gelesen).
    starting: BTreeSet<AccountId>,
    pub sync_status: BTreeMap<AccountId, SyncStatus>,
    /// Ordner je Konto, wie zuletzt aus dem Cache gelesen.
    pub folders: BTreeMap<AccountId, Vec<Folder>>,
    folders_loading: BTreeSet<AccountId>,
    folders_stale: BTreeSet<AccountId>,
}

impl Franko {
    /// Zustand ohne Fenster (für Tests und als Grundlage von [`Franko::boot`]).
    pub fn new(config: BootConfig) -> Result<Self, crate::theme::TokenError> {
        let palettes = Palettes::from_tokens(&config.tokens)?;
        let themes = (palettes.light.iced_theme(), palettes.dark.iced_theme());
        Ok(Self {
            tokens: config.tokens,
            palettes,
            themes,
            settings: config.settings,
            settings_path: config.settings_path,
            system_mode: None,
            windows: BTreeMap::new(),
            started: config.started,
            first_frame_seen: false,
            startup_probe: config.startup_probe,
            secrets: config.secrets,
            secrets_note: None,
            wizard: None,
            passwords: None,
            cache: config.cache,
            store: None,
            cache_note: None,
            engines: BTreeMap::new(),
            starting: BTreeSet::new(),
            sync_status: BTreeMap::new(),
            folders: BTreeMap::new(),
            folders_loading: BTreeSet::new(),
            folders_stale: BTreeSet::new(),
        })
    }

    /// Start: Hauptfenster öffnen, Farbschema des Systems abfragen, Schlüsselbund öffnen; ohne
    /// Konto zusätzlich den Assistenten „Konto hinzufügen“.
    pub fn boot(mut self) -> (Self, Task<Message>) {
        let (_, open) = window::open(main_window_settings());
        let mut tasks = vec![
            iced::system::theme().map(Message::SystemTheme),
            open.map(|id| Message::WindowOpened(id, WindowKind::Main)),
        ];
        if self.secrets.is_none() {
            tasks.push(Task::perform(open_secrets(), Message::SecretsReady));
        }
        if !matches!(self.cache, CacheLocation::Off) {
            tasks.push(Task::perform(
                engines::open_store(self.cache.clone()),
                Message::StoreReady,
            ));
        }
        if self.settings.accounts.is_empty() && !self.startup_probe {
            tasks.push(self.open_account_wizard());
        }
        (self, Task::batch(tasks))
    }

    /// Passwortspeicher, sobald er offen ist.
    pub fn secrets(&self) -> Option<&Arc<dyn SecretStore>> {
        self.secrets.as_ref()
    }

    fn window_of(&self, kind: WindowKind) -> Option<window::Id> {
        self.windows
            .iter()
            .find(|(_, k)| **k == kind)
            .map(|(id, _)| *id)
    }

    fn open_account_wizard(&mut self) -> Task<Message> {
        if let Some(id) = self.window_of(WindowKind::AccountWizard) {
            return window::gain_focus(id);
        }
        if self.wizard.is_none() {
            self.wizard = Some(Wizard::new());
        }
        let (_, open) = window::open(account_window_settings());
        open.map(|id| Message::WindowOpened(id, WindowKind::AccountWizard))
    }

    fn close_window(&self, kind: WindowKind) -> Task<Message> {
        match self.window_of(kind) {
            Some(id) => window::close(id),
            None => Task::none(),
        }
    }

    /// Das aktuell gültige Schema.
    pub fn mode(&self) -> Mode {
        self.settings
            .appearance
            .color_scheme
            .resolve(self.system_mode)
    }

    pub fn ui(&self) -> Ui<'_> {
        Ui {
            p: self.palettes.get(self.mode()),
            t: &self.tokens,
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::SystemTheme(mode) => {
                self.system_mode = match mode {
                    iced::theme::Mode::Dark => Some(Mode::Dark),
                    iced::theme::Mode::Light => Some(Mode::Light),
                    iced::theme::Mode::None => None,
                };
                tracing::debug!(?self.system_mode, "Farbschema des Systems");
                Task::none()
            }
            Message::WindowOpened(id, kind) => {
                self.windows.insert(id, kind);
                Task::none()
            }
            Message::WindowClosed(id) => match self.windows.remove(&id) {
                // Das Hauptfenster schließen beendet Franko.
                Some(WindowKind::Main) => iced::exit(),
                Some(WindowKind::AccountWizard) => {
                    self.wizard = None;
                    Task::none()
                }
                Some(WindowKind::Passwords) => {
                    self.passwords = None;
                    Task::none()
                }
                _ => Task::none(),
            },
            Message::SecretsReady(ready) => self.secrets_ready(ready),
            Message::OpenAccountWizard => self.open_account_wizard(),
            Message::Wizard(msg) => self.wizard_update(msg),
            Message::PasswordEdited(index, value) => {
                if let Some(entry) = self
                    .passwords
                    .as_mut()
                    .and_then(|p| p.entries.get_mut(index))
                {
                    zeroize::Zeroize::zeroize(&mut entry.value);
                    entry.value = value;
                }
                Task::none()
            }
            Message::PasswordsSubmit => self.submit_passwords(),
            Message::PasswordStored(account, secret, result) => {
                if let Err(e) = result {
                    tracing::error!(error = %e, "Passwort nicht gespeichert");
                }
                match self.engines.get(&account) {
                    Some(engine) => {
                        self.sync_status.insert(account, SyncStatus::Connecting);
                        engine.send(EngineCommand::SetPassword(secret));
                        Task::none()
                    }
                    None => self.start_engines(),
                }
            }
            Message::AskPassword(account) => self.ask_password(&account),
            Message::StoreReady(Ok(store)) => {
                self.store = Some(store);
                let ids: Vec<AccountId> = self
                    .settings
                    .accounts
                    .iter()
                    .map(|a| a.id.clone())
                    .collect();
                let mut tasks: Vec<Task<Message>> =
                    ids.into_iter().map(|id| self.load_folders(id)).collect();
                tasks.push(self.start_engines());
                Task::batch(tasks)
            }
            Message::StoreReady(Err(e)) => {
                tracing::error!(error = %e, "Cache nicht geöffnet");
                self.cache_note = Some(format!("Cache nicht verfügbar: {e}"));
                Task::none()
            }
            Message::FoldersLoaded(account, result) => {
                self.folders_loading.remove(&account);
                match result {
                    Ok(folders) => {
                        self.folders.insert(account.clone(), folders);
                    }
                    Err(e) => tracing::error!(error = %e, "Ordner nicht gelesen"),
                }
                if self.folders_stale.remove(&account) {
                    return self.load_folders(account);
                }
                Task::none()
            }
            Message::PasswordLoaded(account, result) => self.password_loaded(account, result),
            Message::Sync(account, update) => self.sync_update(account, update),
            Message::OpenSettings => {
                if let Some((id, _)) = self
                    .windows
                    .iter()
                    .find(|(_, kind)| **kind == WindowKind::Settings)
                {
                    return window::gain_focus(*id);
                }
                let (_, open) = window::open(settings_window_settings());
                open.map(|id| Message::WindowOpened(id, WindowKind::Settings))
            }
            Message::ColorSchemeSelected(scheme) => {
                self.settings.appearance.color_scheme = scheme;
                self.save_settings();
                Task::none()
            }
            Message::Frame => {
                if self.first_frame_seen {
                    return Task::none();
                }
                self.first_frame_seen = true;
                let elapsed = self.started.elapsed();
                tracing::info!(ms = elapsed.as_millis() as u64, "Hauptfenster sichtbar");
                if self.startup_probe {
                    let epoch_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis())
                        .unwrap_or_default();
                    println!(
                        "FRANKO_STARTUP first_frame_epoch_ms={epoch_ms} since_main_ms={}",
                        elapsed.as_millis()
                    );
                    return iced::exit();
                }
                Task::none()
            }
            Message::Noop => Task::none(),
        }
    }

    fn secrets_ready(&mut self, ready: SecretsReady) -> Task<Message> {
        let memory = ready.store.kind() == StoreKind::Memory;
        self.secrets = Some(ready.store);
        if !memory {
            return self.start_engines();
        }
        self.secrets_note =
            Some("Kein Schlüsselbund – Passwörter gelten nur bis zum Beenden.".to_owned());
        if self.settings.accounts.is_empty() {
            return Task::none();
        }
        self.passwords = Some(PasswordPrompt {
            entries: self
                .settings
                .accounts
                .iter()
                .map(|a| PasswordEntry {
                    account: a.id.clone(),
                    label: format!("{} ({})", a.display_name, a.address().unwrap_or_default()),
                    value: String::new(),
                })
                .collect(),
            reason: ready.problem.unwrap_or_default(),
            kind: PromptKind::NoKeyring,
        });
        let (_, open) = window::open(passwords_window_settings());
        open.map(|id| Message::WindowOpened(id, WindowKind::Passwords))
    }

    fn wizard_update(&mut self, msg: WizardMessage) -> Task<Message> {
        let Some(w) = self.wizard.as_mut() else {
            return Task::none();
        };
        match msg {
            WizardMessage::Edit(field, value) => w.edit(field, value),
            WizardMessage::Security(protocol, security) => w.set_security(protocol, security),
            WizardMessage::Auth(protocol, auth) => w.set_auth(protocol, auth),
            WizardMessage::SmtpSamePassword(same) => {
                w.smtp_same_password = same;
                w.smtp.status = wizard::TestStatus::Idle;
            }
            WizardMessage::PlaintextAck(ack) => {
                w.plaintext_ack = ack;
                w.problems.clear();
            }
            WizardMessage::Test => {
                return run_tests(w.begin_test(&[Protocol::Imap, Protocol::Smtp]));
            }
            WizardMessage::TestDone(protocol, outcome) => w.apply_outcome(protocol, outcome),
            WizardMessage::TrustCertificate => {
                let retest = w.trust_current();
                return run_tests(w.begin_test(&retest));
            }
            WizardMessage::RejectCertificate => w.reject_current(),
            WizardMessage::Finish => {
                w.problems = w.check_ready();
                if !w.problems.is_empty() {
                    return Task::none();
                }
                let Some(store) = self.secrets.clone() else {
                    w.problems = vec![
                        "Der Schlüsselbund wird noch geöffnet – bitte versuche es gleich noch einmal."
                            .into(),
                    ];
                    return Task::none();
                };
                let color = self
                    .settings
                    .next_account_color(self.tokens.color.accounts.len());
                match w.build(new_account_id(), color) {
                    Err(problems) => w.problems = problems,
                    Ok(account) => {
                        w.saving = true;
                        let task = Task::perform(
                            wizard::store_passwords(
                                store,
                                account.id.clone(),
                                account.display_name.clone(),
                                w.password_for(Protocol::Imap),
                                w.password_for(Protocol::Smtp),
                            ),
                            |r| Message::Wizard(WizardMessage::Saved(r)),
                        );
                        w.pending_account = Some(account);
                        return task;
                    }
                }
            }
            WizardMessage::Saved(Ok(())) => {
                if let Some(account) = w.pending_account.take() {
                    tracing::info!(konto = %account.id, "Konto angelegt");
                    self.settings.upsert_account(account);
                    self.save_settings();
                }
                self.wizard = None;
                return Task::batch([
                    self.close_window(WindowKind::AccountWizard),
                    self.start_engines(),
                ]);
            }
            WizardMessage::Saved(Err(e)) => {
                w.saving = false;
                w.pending_account = None;
                w.problems = vec![format!("Passwort nicht gespeichert: {e}")];
            }
            WizardMessage::Cancel => {
                self.wizard = None;
                return self.close_window(WindowKind::AccountWizard);
            }
        }
        Task::none()
    }

    /// Startet die Engines aller Konten, die noch keine haben – sobald Cache und Passwortspeicher
    /// bereitstehen (ohne Schlüsselbund erst nach der Passwortabfrage).
    fn start_engines(&mut self) -> Task<Message> {
        let (Some(_), Some(secrets)) = (&self.store, self.secrets.clone()) else {
            return Task::none();
        };
        if self.passwords.is_some() {
            return Task::none();
        }
        let ids: Vec<AccountId> = self
            .settings
            .accounts
            .iter()
            .map(|a| a.id.clone())
            .filter(|id| !self.engines.contains_key(id) && !self.starting.contains(id))
            .collect();
        Task::batch(ids.into_iter().map(|id| {
            self.starting.insert(id.clone());
            Task::perform(
                engines::load_password(secrets.clone(), id.clone()),
                move |r| Message::PasswordLoaded(id.clone(), r),
            )
        }))
    }

    fn password_loaded(
        &mut self,
        account: AccountId,
        result: Result<Option<Secret>, String>,
    ) -> Task<Message> {
        let password = match result {
            Ok(Some(p)) => p,
            Ok(None) => {
                self.starting.remove(&account);
                self.sync_status.insert(account, SyncStatus::NoPassword);
                return Task::none();
            }
            Err(e) => {
                tracing::error!(error = %e, "Passwort nicht gelesen");
                self.starting.remove(&account);
                self.sync_status.insert(account, SyncStatus::NoPassword);
                return Task::none();
            }
        };
        let (Some(store), Some(acc)) = (
            self.store.clone(),
            self.settings.accounts.iter().find(|a| a.id == account),
        ) else {
            self.starting.remove(&account);
            return Task::none();
        };
        self.sync_status.insert(account, SyncStatus::Connecting);
        engines::engine_task(EngineConfig::new(acc, password, store))
    }

    fn sync_update(&mut self, account: AccountId, update: SyncUpdate) -> Task<Message> {
        match update {
            SyncUpdate::Started(handle) => {
                self.starting.remove(&account);
                self.engines.insert(account, handle);
                Task::none()
            }
            SyncUpdate::Stopped => {
                self.engines.remove(&account);
                Task::none()
            }
            SyncUpdate::Event(event) => {
                let status = match event {
                    Event::Connecting => SyncStatus::Connecting,
                    Event::Online(mode) => SyncStatus::Online(mode),
                    Event::Offline { reason, retry_in } => SyncStatus::Offline { reason, retry_in },
                    Event::NeedsAttention(Attention::AuthRejected(_)) => SyncStatus::AuthRejected,
                    Event::NeedsAttention(Attention::Untrusted(_)) => SyncStatus::Untrusted,
                    Event::FoldersChanged | Event::FolderSynced(_) | Event::Idle => {
                        return self.load_folders(account);
                    }
                };
                // Nach dem Verbinden bleibt der Zustand „online“, auch wenn danach noch
                // abgeglichen wird; Fehler ersetzen ihn.
                self.sync_status.insert(account, status);
                Task::none()
            }
        }
    }

    /// Liest die Ordner eines Kontos neu – höchstens ein Lesevorgang je Konto gleichzeitig.
    fn load_folders(&mut self, account: AccountId) -> Task<Message> {
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        if self.folders_loading.contains(&account) {
            self.folders_stale.insert(account);
            return Task::none();
        }
        self.folders_loading.insert(account.clone());
        Task::perform(engines::load_folders(store, account.clone()), move |r| {
            Message::FoldersLoaded(account.clone(), r)
        })
    }

    fn ask_password(&mut self, account: &AccountId) -> Task<Message> {
        let Some(acc) = self.settings.accounts.iter().find(|a| &a.id == account) else {
            return Task::none();
        };
        let keyring = self
            .secrets
            .as_ref()
            .is_some_and(|s| s.kind() != StoreKind::Memory);
        self.passwords = Some(PasswordPrompt {
            entries: vec![PasswordEntry {
                account: acc.id.clone(),
                label: format!(
                    "{} ({})",
                    acc.display_name,
                    acc.address().unwrap_or_default()
                ),
                value: String::new(),
            }],
            reason: String::new(),
            kind: PromptKind::Rejected { keyring },
        });
        if let Some(id) = self.window_of(WindowKind::Passwords) {
            return window::gain_focus(id);
        }
        let (_, open) = window::open(passwords_window_settings());
        open.map(|id| Message::WindowOpened(id, WindowKind::Passwords))
    }

    fn submit_passwords(&mut self) -> Task<Message> {
        let (Some(prompt), Some(store)) = (self.passwords.take(), self.secrets.clone()) else {
            return Task::none();
        };
        let mut tasks = vec![self.close_window(WindowKind::Passwords)];
        let protocols: &[Protocol] = match prompt.kind {
            PromptKind::NoKeyring => &[Protocol::Imap, Protocol::Smtp],
            // Abgelehnt hat der IMAP-Server; das SMTP-Passwort kann ein anderes sein.
            PromptKind::Rejected { .. } => &[Protocol::Imap],
        };
        for entry in &prompt.entries {
            if entry.value.is_empty() {
                continue;
            }
            let secret = Secret::new(entry.value.clone());
            let keys: Vec<SecretKey> = protocols
                .iter()
                .map(|p| SecretKey::new(entry.account.clone(), *p))
                .collect();
            if store.kind() == StoreKind::Memory {
                // Der Arbeitsspeicher blockiert nicht.
                for key in &keys {
                    if let Err(e) = store.set(key, &entry.label, &secret) {
                        tracing::error!(error = %e, "Passwort nicht übernommen");
                    }
                }
                if let Some(engine) = self.engines.get(&entry.account) {
                    self.sync_status
                        .insert(entry.account.clone(), SyncStatus::Connecting);
                    engine.send(EngineCommand::SetPassword(secret));
                }
            } else {
                let account = entry.account.clone();
                tasks.push(Task::perform(
                    engines::store_password(
                        store.clone(),
                        keys,
                        entry.label.clone(),
                        secret.clone(),
                    ),
                    move |r| Message::PasswordStored(account.clone(), secret.clone(), r),
                ));
            }
        }
        tasks.push(self.start_engines());
        Task::batch(tasks)
    }

    fn save_settings(&self) {
        if let Some(path) = &self.settings_path
            && let Err(e) = settings_file::save(path, &self.settings)
        {
            tracing::error!(error = %e, "Einstellungen nicht gespeichert");
        }
    }

    pub fn view(&self, window: window::Id) -> Element<'_, Message> {
        match self.windows.get(&window) {
            Some(WindowKind::Settings) => {
                ui::settings_window::view(self.ui(), self.settings.appearance.color_scheme)
            }
            Some(WindowKind::AccountWizard) => match &self.wizard {
                Some(w) => ui::account_window::view(self.ui(), w),
                None => iced::widget::space().into(),
            },
            Some(WindowKind::Passwords) => match &self.passwords {
                Some(prompt) => ui::passwords_window::view(self.ui(), prompt),
                None => iced::widget::space().into(),
            },
            // Fenster, deren Öffnen noch nicht gemeldet ist, sind das Hauptfenster.
            Some(WindowKind::Main) | None => self.main_view(),
        }
    }

    /// Inhalt des Hauptfensters.
    pub fn main_view(&self) -> Element<'_, Message> {
        ui::main_window::view(
            self.ui(),
            ui::main_window::MainData {
                accounts: &self.settings.accounts,
                note: self.secrets_note.as_deref().or(self.cache_note.as_deref()),
                folders: &self.folders,
                status: &self.sync_status,
            },
        )
    }

    pub fn title(&self, window: window::Id) -> String {
        match self.windows.get(&window) {
            Some(WindowKind::Settings) => "Einstellungen – Franko".to_owned(),
            Some(WindowKind::AccountWizard) => "Konto hinzufügen – Franko".to_owned(),
            Some(WindowKind::Passwords) => "Passwort – Franko".to_owned(),
            _ => "Franko".to_owned(),
        }
    }

    pub fn theme(&self, _window: window::Id) -> Theme {
        match self.mode() {
            Mode::Light => self.themes.0.clone(),
            Mode::Dark => self.themes.1.clone(),
        }
    }

    pub fn style(&self, _theme: &Theme) -> iced::theme::Style {
        let p = self.palettes.get(self.mode());
        iced::theme::Style {
            background_color: p.background,
            text_color: p.text,
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            iced::system::theme_changes().map(Message::SystemTheme),
            window::close_events().map(Message::WindowClosed),
            keyboard::listen().filter_map(shortcut),
        ];
        if !self.first_frame_seen {
            subs.push(window::frames().map(|_| Message::Frame));
        }
        Subscription::batch(subs)
    }
}

/// Tastenkürzel, die überall gelten.
fn shortcut(event: keyboard::Event) -> Option<Message> {
    match event {
        keyboard::Event::KeyPressed { key, modifiers, .. }
            if modifiers.command() && !modifiers.contains(Modifiers::SHIFT) =>
        {
            match key.as_ref() {
                // Strg+, (macOS: Cmd+,) öffnet die Einstellungen.
                Key::Character(",") => Some(Message::OpenSettings),
                _ => None,
            }
        }
        _ => None,
    }
}

fn main_window_settings() -> window::Settings {
    window::Settings {
        size: Size::new(1440.0, 900.0),
        min_size: Some(Size::new(960.0, 560.0)),
        ..window::Settings::default()
    }
}

fn settings_window_settings() -> window::Settings {
    window::Settings {
        size: Size::new(760.0, 520.0),
        min_size: Some(Size::new(560.0, 400.0)),
        ..window::Settings::default()
    }
}

fn account_window_settings() -> window::Settings {
    window::Settings {
        size: Size::new(760.0, 820.0),
        min_size: Some(Size::new(600.0, 480.0)),
        ..window::Settings::default()
    }
}

fn passwords_window_settings() -> window::Settings {
    window::Settings {
        size: Size::new(560.0, 440.0),
        min_size: Some(Size::new(440.0, 320.0)),
        ..window::Settings::default()
    }
}

/// Zufällige Konto-ID.
fn new_account_id() -> AccountId {
    use rand::RngCore as _;
    let mut raw = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut raw);
    AccountId::from_random(raw)
}

/// Startet Verbindungstests im Hintergrund.
fn run_tests(jobs: Vec<(Protocol, franko_core::account::ServerConfig, Secret)>) -> Task<Message> {
    Task::batch(jobs.into_iter().map(|(protocol, cfg, password)| {
        Task::perform(wizard::run_test(protocol, cfg, password), move |outcome| {
            Message::Wizard(WizardMessage::TestDone(protocol, outcome))
        })
    }))
}

/// Öffnet den Schlüsselbund (blockierend, daher in einem eigenen Thread).
async fn open_secrets() -> SecretsReady {
    match tokio::task::spawn_blocking(franko_secrets::open_default).await {
        Ok((store, problem)) => SecretsReady {
            store,
            problem: problem.map(|e| e.to_string()),
        },
        Err(e) => SecretsReady {
            store: Arc::new(MemoryStore::default()),
            problem: Some(e.to_string()),
        },
    }
}
