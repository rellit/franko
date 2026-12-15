//! Zustand, Nachrichten und Ablauf der Anwendung (Iced-Daemon mit mehreren Fenstern).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use franko_core::account::{AccountId, Protocol};
use franko_core::secret::Secret;
use franko_core::settings::{ColorScheme, Mode, Settings};
use franko_secrets::{MemoryStore, SecretKey, SecretStore, StoreKind};
use iced::keyboard::{self, Key, Modifiers};
use iced::{Element, Size, Subscription, Task, Theme, window};

use crate::settings_file;
use crate::theme::{Palettes, Tokens};
use crate::ui::passwords_window::{PasswordEntry, PasswordPrompt};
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
            Message::PasswordsSubmit => {
                if let (Some(prompt), Some(store)) = (self.passwords.take(), &self.secrets) {
                    for entry in &prompt.entries {
                        if entry.value.is_empty() {
                            continue;
                        }
                        let secret = Secret::new(entry.value.clone());
                        for protocol in [Protocol::Imap, Protocol::Smtp] {
                            let key = SecretKey::new(entry.account.clone(), protocol);
                            // Nur der Arbeitsspeicher-Speicher landet hier; er blockiert nicht.
                            if let Err(e) = store.set(&key, &entry.label, &secret) {
                                tracing::error!(error = %e, "Passwort nicht übernommen");
                            }
                        }
                    }
                }
                self.close_window(WindowKind::Passwords)
            }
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
            return Task::none();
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
                return self.close_window(WindowKind::AccountWizard);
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
                note: self.secrets_note.as_deref(),
            },
        )
    }

    pub fn title(&self, window: window::Id) -> String {
        match self.windows.get(&window) {
            Some(WindowKind::Settings) => "Einstellungen – Franko".to_owned(),
            Some(WindowKind::AccountWizard) => "Konto hinzufügen – Franko".to_owned(),
            Some(WindowKind::Passwords) => "Passwörter – Franko".to_owned(),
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
