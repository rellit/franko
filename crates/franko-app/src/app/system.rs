//! Desktop-Integration und Einstellungen aus M14: Benachrichtigungen über neue Mails, Symbol im
//! Infobereich, Schließen in den Infobereich, Tastenkürzel ändern, Cache leeren, Protokoll und
//! Speicherorte.

use std::path::PathBuf;

use franko_core::account::{AccountId, ImageRule};
use franko_core::i18n::{tr, trf};
use franko_core::keys::{Command, Shortcut};
use franko_core::notify::Notice;
use franko_core::settings::LogLevel;
use franko_store::{FolderId, MessageSummary};
use iced::keyboard::{Key, Modifiers, key::Named};
use iced::{Task, window};

use super::{Franko, Message, WindowKind};
use crate::desktop::{self, DesktopEvent, icon::IconColors};
use crate::folders::Role;
use crate::sync::{self as engines, CacheLocation};

/// Höchstens so viele neue Mails je Abgleich lesen (Sammelmeldung zählt bis hier).
const NEW_MAIL_LIMIT: usize = 100;

/// Nachrichten der M14-Einstellungen und der Desktop-Integration.
#[derive(Debug, Clone)]
pub enum SystemMsg {
    CloseToTray(bool),
    /// Beim Start nach neuen Versionen fragen (M15).
    CheckUpdates(bool),
    Notify(AccountId, bool),
    Prefetch(AccountId, u32),
    PollInterval(AccountId, u32),
    Connections(AccountId, u32),
    Images(AccountId, ImageRule),
    CheckSubject(bool),
    CheckAttachment(bool),
    /// Neues Kürzel für einen Befehl aufnehmen (`None`: abbrechen).
    Capture(Option<Command>),
    ClearShortcut(Command),
    ResetShortcut(Command),
    ResetShortcuts,
    LogLevel(LogLevel),
    OpenPath(PathBuf),
    /// Cache eines bzw. aller Konten leeren.
    ClearCache(Option<AccountId>),
    CacheCleared(AccountId, Result<(), String>),
    /// „Server ändern …“ öffnet den Assistenten mit den Angaben des Kontos (M13).
    EditServers(AccountId),
    /// „Konto entfernen“ (`false`) fragt in der Seite nach, „Endgültig entfernen“ (`true`).
    RemoveAccount(AccountId, bool),
    CancelRemove,
    /// Konto in der Reihenfolge eins nach oben (`true`) oder unten.
    MoveAccount(AccountId, bool),
    AccountRemoved(AccountId, Result<(), String>),
    /// Kontoname ändern (F6): Feld öffnen, tippen, übernehmen (Enter, ✓), verwerfen (Esc, ✕).
    RenameStart(AccountId),
    RenameInput(String),
    RenameSave,
    RenameCancel,
    Desktop(DesktopEvent),
    /// Ergebnis der Suche nach neuen Mails in einem Posteingang: höchste UID, neue ungelesene.
    NewMail(FolderId, Result<(Option<u32>, Vec<MessageSummary>), String>),
    /// Diese Mails aus gezeigten Benachrichtigungen sind noch ungelesen.
    StillUnseen(Vec<i64>, Result<Vec<i64>, String>),
}

/// Was nach dem Anhalten einer Engine geschieht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterStop {
    /// Mit neuen Einstellungen wieder starten.
    Restart,
    /// Cache leeren, dann wieder starten.
    ClearCache,
    /// Konto entfernen (Cache, Postausgang, Schlüsselbund, Zertifikatskopien).
    Remove,
}

/// Eine gezeigte Benachrichtigung (für Tests und das Protokoll der Sitzung).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub title: String,
    pub body: String,
    /// Zeilen-ID der Mail, die ein Klick öffnet.
    pub open: Option<i64>,
    /// Mails, für die sie steht. Ist keine davon mehr ungelesen, nimmt Franko sie zurück.
    pub mails: Vec<i64>,
    /// Kennung beim Desktop.
    pub key: u64,
    /// Schon zurückgenommen (alle Mails gelesen, verschoben oder gelöscht).
    pub closed: bool,
}

impl Franko {
    pub(super) fn system_update(&mut self, msg: SystemMsg) -> Task<Message> {
        match msg {
            SystemMsg::CloseToTray(on) => {
                self.settings.general.close_to_tray = on;
                self.save_settings();
                Task::none()
            }
            SystemMsg::CheckUpdates(on) => {
                self.settings.general.check_updates = on;
                if !on {
                    self.update = None;
                }
                self.save_settings();
                Task::none()
            }
            SystemMsg::Notify(account, on) => self.edit_account(&account, false, |a| a.notify = on),
            SystemMsg::Prefetch(account, days) => {
                self.edit_account(&account, true, |a| a.sync.prefetch_days = days)
            }
            SystemMsg::PollInterval(account, secs) => {
                self.edit_account(&account, true, |a| a.sync.poll_interval_secs = secs)
            }
            SystemMsg::Connections(account, n) => {
                self.edit_account(&account, true, |a| a.sync.max_connections = n.max(1))
            }
            SystemMsg::Images(account, rule) => {
                self.edit_account(&account, false, |a| a.images = rule)
            }
            SystemMsg::CheckSubject(on) => {
                self.settings.writing.check_subject = on;
                self.save_settings();
                Task::none()
            }
            SystemMsg::CheckAttachment(on) => {
                self.settings.writing.check_attachment = on;
                self.save_settings();
                Task::none()
            }
            SystemMsg::Capture(command) => {
                self.capture = command;
                Task::none()
            }
            SystemMsg::ClearShortcut(command) => {
                self.settings.keys.insert(command, String::new());
                self.keys_changed()
            }
            SystemMsg::ResetShortcut(command) => {
                self.settings.keys.remove(&command);
                self.keys_changed()
            }
            SystemMsg::ResetShortcuts => {
                self.settings.keys.clear();
                self.keys_changed()
            }
            SystemMsg::LogLevel(level) => {
                self.settings.advanced.log_level = level;
                crate::logging::set_level(level);
                self.save_settings();
                Task::none()
            }
            SystemMsg::OpenPath(path) => Task::perform(
                engines::blocking(move || {
                    std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
                    opener::open(&path).map_err(|e| e.to_string())
                }),
                |r| {
                    if let Err(e) = r {
                        tracing::warn!(error = %e, "Ordner nicht geöffnet");
                    }
                    Message::Noop
                },
            ),
            SystemMsg::ClearCache(account) => {
                let ids: Vec<AccountId> = self
                    .settings
                    .accounts
                    .iter()
                    .map(|a| a.id.clone())
                    .filter(|id| account.as_ref().is_none_or(|a| a == id))
                    .collect();
                Task::batch(ids.into_iter().map(|id| self.clear_cache(id)))
            }
            SystemMsg::CacheCleared(account, result) => {
                self.clearing.retain(|a| *a != account);
                if let Err(e) = &result {
                    tracing::error!(error = %e, "Cache nicht geleert");
                }
                // Ordner-IDs sind neu: Ansicht und Zustand des Kontos verwerfen.
                if let Some(folders) = self.folders.remove(&account) {
                    for f in folders {
                        self.notify_marks.forget(&f.id);
                        self.folder_account.remove(&f.id);
                        self.folder_names.remove(&f.id);
                    }
                }
                self.roles.remove(&account);
                let home = self.home_source();
                let text = match result {
                    Ok(()) => tr("Cache geleert – Franko lädt die Mails neu.").to_owned(),
                    Err(e) => trf("Nicht möglich: {error}", &[("error", &e)]),
                };
                Task::batch([
                    self.update(Message::SelectSource(home)),
                    self.load_folders(account),
                    self.start_engines(),
                    self.show_toast(text, None),
                ])
            }
            SystemMsg::EditServers(account) => self.edit_servers(&account),
            SystemMsg::MoveAccount(account, up) => {
                self.move_account(&account, up);
                Task::none()
            }
            SystemMsg::RenameStart(account) => {
                let Some(name) = self
                    .settings
                    .account(&account)
                    .map(|a| a.display_name.clone())
                else {
                    return Task::none();
                };
                self.rename = Some((account, name));
                Task::batch([
                    iced::widget::operation::focus(crate::ui::system_pages::RENAME_INPUT),
                    iced::widget::operation::select_all(crate::ui::system_pages::RENAME_INPUT),
                ])
            }
            SystemMsg::RenameInput(text) => {
                if let Some((_, draft)) = &mut self.rename {
                    *draft = text;
                }
                Task::none()
            }
            SystemMsg::RenameSave => {
                let Some((account, draft)) = self.rename.take() else {
                    return Task::none();
                };
                let name = draft.trim();
                if name.is_empty() {
                    // Ohne Namen bleibt das Feld offen.
                    self.rename = Some((account, draft));
                    return Task::none();
                }
                if let Some(a) = self.settings.account_mut(&account)
                    && a.display_name != name
                {
                    a.display_name = name.to_owned();
                    self.save_settings();
                }
                Task::none()
            }
            SystemMsg::RenameCancel => {
                self.rename = None;
                Task::none()
            }
            SystemMsg::RemoveAccount(account, false) => {
                self.removing = Some(account);
                Task::none()
            }
            SystemMsg::RemoveAccount(account, true) => {
                self.removing = None;
                if self.clearing.contains(&account) {
                    return Task::none();
                }
                self.clearing.push(account.clone());
                self.stop_engine(account, AfterStop::Remove)
            }
            SystemMsg::CancelRemove => {
                self.removing = None;
                Task::none()
            }
            SystemMsg::AccountRemoved(account, result) => self.account_removed(account, result),
            SystemMsg::Desktop(event) => self.desktop_event(event),
            SystemMsg::NewMail(folder, result) => self.new_mail_found(folder, result),
            SystemMsg::StillUnseen(asked, result) => {
                match result {
                    Ok(unseen) => self.close_read_notices(&asked, &unseen),
                    Err(e) => tracing::warn!(error = %e, "Benachrichtigungen nicht geprüft"),
                }
                Task::none()
            }
        }
    }

    /// Ändert ein Konto, speichert und startet bei Bedarf seine Engine neu.
    fn edit_account(
        &mut self,
        account: &AccountId,
        restart: bool,
        edit: impl FnOnce(&mut franko_core::account::Account),
    ) -> Task<Message> {
        let Some(a) = self.settings.accounts.iter_mut().find(|a| &a.id == account) else {
            return Task::none();
        };
        edit(a);
        self.save_settings();
        if restart {
            self.stop_engine(account.clone(), AfterStop::Restart)
        } else {
            Task::none()
        }
    }

    fn keys_changed(&mut self) -> Task<Message> {
        self.keymap = franko_core::keys::Keymap::new(&self.settings.keys);
        self.capture = None;
        self.save_settings();
        Task::none()
    }

    /// Taste im Einstellungsfenster, während ein Kürzel aufgenommen wird.
    pub(super) fn capture_key(&mut self, command: Command, key: &Key, modifiers: Modifiers) {
        match key.as_ref() {
            Key::Named(Named::Escape) => self.capture = None,
            // Nur Umschalttasten: weiter warten.
            Key::Named(Named::Shift | Named::Control | Named::Alt | Named::Super | Named::Meta) => {
            }
            _ => {
                if let Some(shortcut) = super::shortcut_of(key, modifiers) {
                    self.capture = None;
                    self.set_shortcut(command, shortcut);
                }
            }
        }
    }

    fn set_shortcut(&mut self, command: Command, shortcut: Shortcut) {
        if shortcut == command.default_shortcut() {
            self.settings.keys.remove(&command);
        } else {
            self.settings.keys.insert(command, shortcut.to_string());
        }
        let _ = self.keys_changed();
    }

    // --------------------------------------------------------------------------------------------
    // Engines anhalten (Cache leeren, geänderte Synchronisation)

    /// Hält die Engine eines Kontos an und führt danach `then` aus; läuft keine, sofort.
    pub(super) fn stop_engine(&mut self, account: AccountId, then: AfterStop) -> Task<Message> {
        match self.engines.get(&account) {
            Some(engine) => {
                engine.send(franko_imap::sync::EngineCommand::Shutdown);
                self.after_stop.insert(account, then);
                Task::none()
            }
            None => self.engine_stopped(account, then),
        }
    }

    /// Die Engine ist angehalten (Meldung `Stopped`).
    pub(super) fn engine_stopped(&mut self, account: AccountId, then: AfterStop) -> Task<Message> {
        match then {
            AfterStop::Restart => self.start_engines(),
            AfterStop::ClearCache => {
                let Some(store) = self.store.clone() else {
                    self.clearing.retain(|a| *a != account);
                    return Task::none();
                };
                let id = account.clone();
                Task::perform(
                    engines::blocking(move || store.clear_cache(&id).map_err(|e| e.to_string())),
                    move |r| Message::System(SystemMsg::CacheCleared(account.clone(), r)),
                )
            }
            AfterStop::Remove => {
                let Some(settings) = self
                    .settings
                    .accounts
                    .iter()
                    .find(|a| a.id == account)
                    .cloned()
                else {
                    self.clearing.retain(|a| *a != account);
                    return Task::none();
                };
                let store = self.store.clone();
                let secrets = self.secrets.clone();
                let certs = self.cert_dir();
                Task::perform(
                    engines::blocking(move || {
                        if let Some(store) = store {
                            store
                                .remove_account(&settings.id)
                                .map_err(|e| e.to_string())?;
                        }
                        if let Some(secrets) = secrets {
                            crate::access::forget_account(secrets.as_ref(), &settings)?;
                        }
                        if let Some(dir) = certs {
                            crate::access::forget_cert_copies(&dir, &settings);
                        }
                        Ok(())
                    }),
                    move |r| Message::System(SystemMsg::AccountRemoved(account.clone(), r)),
                )
            }
        }
    }

    /// Tauscht ein Konto mit seinem Nachbarn. Was ein Konto über seinen Index anspricht (Ansicht,
    /// Menüs, Suche, Einstellungsseite), zieht mit um.
    fn move_account(&mut self, account: &AccountId, up: bool) {
        use crate::ui::settings_window::Page;
        self.account_menu = None;
        let accounts = &mut self.settings.accounts;
        let Some(from) = accounts.iter().position(|a| &a.id == account) else {
            return;
        };
        let to = if up {
            from.checked_sub(1)
        } else {
            Some(from + 1).filter(|to| *to < accounts.len())
        };
        let Some(to) = to else {
            return;
        };
        accounts.swap(from, to);
        self.save_settings();
        let index = |i: usize| match i {
            i if i == from => to,
            i if i == to => from,
            i => i,
        };
        use crate::reader::Source;
        let source = |s: Source| match s {
            Source::Role(i, role) => Source::Role(index(i), role),
            s => s,
        };
        self.list.source = source(self.list.source);
        if let Some(saved) = &mut self.search.saved {
            saved.source = source(saved.source);
        }
        self.search.account = self.search.account.map(index);
        self.folder_menu = self.folder_menu.map(source);
        self.drag.over = self.drag.over.map(source);
        self.settings_page = match self.settings_page {
            Page::Account(i) => Page::Account(index(i)),
            Page::Folders(i) => Page::Folders(index(i)),
            page => page,
        };
        // Zählt über die Identitäten aller Konten; die Vorgabe ist wieder die erste.
        self.keys.generate_for = None;
        self.index_folders();
    }

    /// „Server ändern …“: Assistent mit den Angaben des Kontos.
    fn edit_servers(&mut self, account: &AccountId) -> Task<Message> {
        let Some(a) = self.settings.accounts.iter().find(|a| &a.id == account) else {
            return Task::none();
        };
        let wizard = crate::wizard::Wizard::for_account(a);
        // Ein offener Assistent behält seine Eingaben (siehe `open_account_wizard`).
        if self.wizard.is_none() {
            self.wizard = Some(wizard);
        }
        self.raise_window(WindowKind::AccountWizard, super::account_window_settings())
            .unwrap_or_else(|| self.open_wizard_window())
    }

    fn account_removed(&mut self, account: AccountId, result: Result<(), String>) -> Task<Message> {
        self.clearing.retain(|a| *a != account);
        if let Err(e) = result {
            tracing::error!(error = %e, "Konto nicht vollständig entfernt");
            return self.show_toast(trf("Nicht möglich: {error}", &[("error", &e)]), None);
        }
        tracing::info!(konto = %account, "Konto entfernt");
        if let Some(folders) = self.folders.remove(&account) {
            for f in folders {
                self.notify_marks.forget(&f.id);
                self.folder_account.remove(&f.id);
                self.folder_names.remove(&f.id);
            }
        }
        self.roles.remove(&account);
        self.sync_status.remove(&account);
        self.settings.accounts.retain(|a| a.id != account);
        self.save_settings();
        self.settings_page = crate::ui::settings_window::Page::General;
        let home = self.home_source();
        Task::batch([
            self.update(Message::SelectSource(home)),
            self.load_outbox(),
            self.show_toast(tr("Konto entfernt.").to_owned(), None),
        ])
    }

    fn clear_cache(&mut self, account: AccountId) -> Task<Message> {
        if self.clearing.contains(&account) {
            return Task::none();
        }
        self.clearing.push(account.clone());
        self.stop_engine(account, AfterStop::ClearCache)
    }

    // --------------------------------------------------------------------------------------------
    // Benachrichtigungen

    /// Nach dem Abgleich eines Ordners: Ist es ein Posteingang, nach neuen Mails sehen.
    pub(super) fn check_new_mail(
        &mut self,
        account: &AccountId,
        folder: FolderId,
    ) -> Task<Message> {
        let Some(index) = self.settings.accounts.iter().position(|a| &a.id == account) else {
            return Task::none();
        };
        if !self
            .role_folders(Some(index), Role::Inbox)
            .contains(&folder)
        {
            return Task::none();
        }
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        let after = self.notify_marks.after(&folder);
        Task::perform(
            engines::blocking(move || {
                let top = store.max_uid(folder).map_err(|e| e.to_string())?;
                let fresh = match after {
                    Some(after) => store
                        .unseen_after(folder, after, NEW_MAIL_LIMIT)
                        .map_err(|e| e.to_string())?,
                    None => Vec::new(),
                };
                Ok((top, fresh))
            }),
            move |r| Message::System(SystemMsg::NewMail(folder, r)),
        )
    }

    fn new_mail_found(
        &mut self,
        folder: FolderId,
        result: Result<(Option<u32>, Vec<MessageSummary>), String>,
    ) -> Task<Message> {
        let (top, fresh) = match result {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(error = %e, "Neue Mails nicht gelesen");
                return Task::none();
            }
        };
        let enabled = self
            .folder_account
            .get(&folder)
            .and_then(|i| self.settings.accounts.get(*i))
            .is_some_and(|a| a.notify);
        let fresh = fresh.into_iter().map(|m| (m.uid, m)).collect();
        for notice in self.notify_marks.update(folder, top, fresh, enabled) {
            self.notice_key += 1;
            let key = self.notice_key;
            let shown = match notice {
                Notice::Single(m) => Shown {
                    title: if m.from_text.is_empty() {
                        tr("Neue Mail").to_owned()
                    } else {
                        m.from_text.clone()
                    },
                    body: if m.subject_text.is_empty() {
                        tr("(kein Betreff)").to_owned()
                    } else {
                        m.subject_text.clone()
                    },
                    open: Some(m.id),
                    mails: vec![m.id],
                    key,
                    closed: false,
                },
                Notice::Many(mails) => Shown {
                    title: "Franko".to_owned(),
                    body: trf("{count} neue Mails", &[("count", &mails.len().to_string())]),
                    open: None,
                    mails: mails.iter().map(|m| m.id).collect(),
                    key,
                    closed: false,
                },
            };
            if self.desktop {
                desktop::notify(
                    shown.key,
                    shown.title.clone(),
                    shown.body.clone(),
                    shown.open,
                    tr("Öffnen").to_owned(),
                );
            }
            if self.notices.len() >= 50 {
                self.notices.remove(0);
            }
            self.notices.push(shown);
        }
        Task::none()
    }

    /// Sind Mails aus gezeigten Benachrichtigungen inzwischen gelesen oder weg? Liegen bleibende
    /// Meldungen zählen manche Taskleisten sonst weiter mit.
    pub(super) fn check_open_notices(&self) -> Task<Message> {
        let mails: Vec<i64> = self
            .notices
            .iter()
            .filter(|n| !n.closed)
            .flat_map(|n| n.mails.iter().copied())
            .collect();
        let Some(store) = self.store.clone().filter(|_| !mails.is_empty()) else {
            return Task::none();
        };
        let asked = mails.clone();
        Task::perform(
            engines::blocking(move || store.unseen_of(&mails).map_err(|e| e.to_string())),
            move |r| Message::System(SystemMsg::StillUnseen(asked.clone(), r)),
        )
    }

    fn close_read_notices(&mut self, asked: &[i64], unseen: &[i64]) {
        for n in self.notices.iter_mut().filter(|n| !n.closed) {
            let known = n.mails.iter().all(|m| asked.contains(m));
            if known && !n.mails.iter().any(|m| unseen.contains(m)) {
                n.closed = true;
                if self.desktop {
                    desktop::close_notification(n.key);
                }
            }
        }
    }

    // --------------------------------------------------------------------------------------------
    // Infobereich

    pub(crate) fn icon_colors(&self) -> IconColors {
        let p = &self.palettes.light;
        IconColors {
            accent: p.accent,
            on_accent: p.on_accent,
            badge: p.danger,
        }
    }

    /// Ungelesene in den Posteingängen aller Konten (Infobereich) – auch der Konten, die nicht
    /// zur gemeinsamen Ansicht gehören.
    pub fn inbox_unread(&self) -> u32 {
        self.role_folders(None, Role::Inbox)
            .into_iter()
            .filter_map(|f| self.folder_by_id(f).map(|(_, folder)| folder.unseen))
            .sum()
    }

    fn tray_tooltip(unread: u32) -> String {
        match unread {
            0 => tr("Keine ungelesenen Mails").to_owned(),
            1 => tr("1 ungelesene Mail").to_owned(),
            n => trf("{count} ungelesene Mails", &[("count", &n.to_string())]),
        }
    }

    /// Legt das Symbol im Infobereich an (sobald das Hauptfenster offen ist).
    pub(super) fn start_tray(&mut self) {
        if !self.desktop || self.tray.is_some() {
            return;
        }
        let unread = self.inbox_unread();
        let Some(icon) = desktop::icon::render(desktop::ICON_SIZE, self.icon_colors(), unread)
        else {
            return;
        };
        let labels = desktop::Labels {
            title: "Franko".to_owned(),
            open: tr("Franko öffnen").to_owned(),
            quit: tr("Beenden").to_owned(),
        };
        self.tray = desktop::Tray::start(labels, icon, Self::tray_tooltip(unread));
    }

    /// Zahl im Symbol nachziehen (nach dem Lesen der Ordner).
    pub(super) fn refresh_tray(&mut self) {
        let unread = self.inbox_unread();
        if self.desktop {
            desktop::show_badge(unread);
        }
        let colors = self.icon_colors();
        if let Some(tray) = &mut self.tray {
            tray.show_unread(unread, Self::tray_tooltip(unread), colors);
        }
    }

    /// Schließen des Hauptfensters: in den Infobereich oder beenden.
    pub(super) fn close_main(&mut self, id: window::Id) -> Task<Message> {
        if self.settings.general.close_to_tray && self.tray.is_some() && self.tray_available {
            self.main_hidden = true;
            self.save_geometry();
            return window::set_mode(id, window::Mode::Hidden);
        }
        window::close(id)
    }

    fn show_main(&mut self) -> Task<Message> {
        let Some(id) = self.window_of(WindowKind::Main) else {
            return Task::none();
        };
        self.main_hidden = false;
        Task::batch([
            window::set_mode(id, window::Mode::Windowed),
            window::minimize(id, false),
            window::gain_focus(id),
        ])
    }

    fn desktop_event(&mut self, event: DesktopEvent) -> Task<Message> {
        match event {
            DesktopEvent::Show | DesktopEvent::Toggle => self.show_main(),
            DesktopEvent::Quit => {
                self.save_geometry();
                iced::exit()
            }
            DesktopEvent::Open(mail) => {
                Task::batch([self.show_main(), self.open_mail_window(mail)])
            }
            DesktopEvent::TrayAvailable(on) => {
                self.tray_available = on;
                if !on {
                    self.tray = None;
                }
                Task::none()
            }
        }
    }
}

/// Speicherorte für die Seite „Erweitert“ (Beschriftung, Ordner).
pub(super) fn locations(
    settings_path: Option<&std::path::Path>,
    cache: &CacheLocation,
) -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    if let Some(dir) = settings_path.and_then(|p| p.parent()) {
        out.push(("Einstellungen", dir.to_path_buf()));
    }
    if let CacheLocation::Disk { data, cache } = cache {
        out.push(("Daten und Offline-Warteschlange", data.clone()));
        out.push(("Cache (Mailinhalte)", cache.clone()));
        out.push(("Protokoll", data.join("logs")));
    }
    out
}
