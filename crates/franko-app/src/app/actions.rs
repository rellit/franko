//! Aktionen in der Oberfläche (M08): Auswahl → Plan ([`crate::actions`]) → Cache und
//! Warteschlange; Hinweisleiste mit Rückgängig, Rückfrage, Tastenkürzel, Verschiebe-Knöpfe,
//! Kontextmenüs, Ordneraktionen und Drag & Drop.

use std::collections::BTreeSet;
use std::time::Duration;

use franko_core::account::AccountId;
use franko_core::action::Action;
use franko_core::buttons::{ButtonTarget, MoveButton};
use franko_core::i18n::{tr, trf};
use franko_core::keys::{Command, Keymap, Shortcut};
use franko_core::mailbox::{encode_mutf7, leaf_and_depth};
use franko_imap::sync::EngineCommand;
use franko_store::{FolderId, MessageSummary, Store};
use iced::keyboard::{Key, Modifiers, key::Named};
use iced::{Task, window};

use super::{Area, Franko, Message, Pane, unix_now};
use crate::actions::{self as plan, Folders, Op, Picked, Plan, Verb};
use crate::compose::Kind;
use crate::drag::{Dragged, Release};
use crate::folders::Role;
use crate::reader::{self, Source};
use crate::sync as engines;
use crate::ui::toolbar_page::ToolbarMsg;

/// So lange steht die Hinweisleiste.
pub const TOAST_SECS: u64 = 8;

/// Wo eine Aktion ausgelöst wurde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Liste und Vorschau des Hauptfensters.
    List,
    /// Ein Mail-Fenster.
    Window(window::Id),
}

/// Ordneraktionen aus dem Kontextmenü.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderVerb {
    NewSubfolder,
    Rename,
    Delete,
    Subscribe(bool),
    MarkAllSeen,
    Empty,
}

/// Zeiger und Ziele für Drag & Drop.
#[derive(Debug, Clone, PartialEq)]
pub enum DragMsg {
    /// Gedrückt auf einer Zeile der Liste.
    PressRow(i64),
    /// Linke Maustaste irgendwo gedrückt (für Ordner im Baum).
    Pressed,
    Moved(f32, f32),
    Released,
    Enter(Source),
    Exit(Source),
}

#[derive(Debug, Clone)]
pub enum ActionMsg {
    /// Auf die Auswahl der Liste.
    Run(Verb),
    /// Auf bestimmte Zeilen (Kontextmenü, Mail-Fenster, Ablegen).
    RunOn(Verb, Vec<i64>, Origin),
    /// Verschiebe-Knopf (Index in `settings.toolbar.buttons`) auf die Auswahl der Liste.
    Button(usize),
    /// Verschiebe-Knopf auf bestimmte Mails (Mail-Fenster).
    ButtonOn(usize, Vec<i64>, Origin),
    /// „…“-Menü der Leiste eines Mail-Fensters auf- oder zuklappen.
    WindowOverflow(window::Id, bool),
    /// Zusammenfassungen der betroffenen Mails sind gelesen.
    Picked(Verb, Vec<i64>, Origin, Result<Vec<MessageSummary>, String>),
    /// In Cache und Warteschlange geschrieben.
    Applied(Result<Applied, String>),
    /// Rückgängig: ein bestimmter Schritt (Knopf in der Hinweisleiste) oder der letzte (Strg+Z).
    Undo(Option<u64>),
    ToastExpired(u64),
    ToastClose,
    /// Antwort auf die Rückfrage.
    Confirm(bool),
    RowMenu(Option<i64>),
    /// Offene Menüs schließen (Klick daneben).
    CloseMenus,
    Folder(FolderId, FolderVerb),
    /// Konto-Kontextmenü: alle Ordner des Kontos als gelesen markieren.
    AccountSeen(AccountId),
    /// „Alle als gelesen markieren“ ist geschrieben: die Mails, die bis eben ungelesen waren
    /// (Ordner und Mail, für Rückgängig).
    AllSeen(AccountId, Result<Vec<(FolderId, i64)>, String>),
    FormName(String),
    FormSubmit,
    FormCancel,
    /// „…“-Menü der Aktionsleiste.
    Overflow(bool),
    Drag(DragMsg),
    /// Tastenkürzel neu belegen (leer: keins); wird gespeichert.
    Rebind(Command, String),
    Toolbar(ToolbarMsg),
}

/// Was geschrieben wurde.
#[derive(Debug, Clone, Default)]
pub struct Applied {
    pub accounts: BTreeSet<AccountId>,
    /// Übertragungen, deren Inhalt die Engine erst holen muss (Ordner und UID der Quelle).
    pub waiting: Vec<(Op, FolderId, u32)>,
}

/// Hinweisleiste unten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub serial: u64,
    pub text: String,
    /// Schritt im Rückgängig-Stapel (Knopf „Rückgängig“).
    pub undo: Option<u64>,
    /// Verzögert gesendete Mail im Postausgang („Rückgängig“ holt sie zurück).
    pub outbox: Option<i64>,
}

/// Offene Rückfrage.
#[derive(Debug, Clone)]
pub struct Confirm {
    pub text: String,
    /// Beschriftung des bestätigenden Knopfs.
    pub button: String,
    pending: Pending,
}

#[derive(Debug, Clone)]
enum Pending {
    Plan(Plan, Vec<i64>, Origin),
    Folder(AccountId, Action),
    Empty(AccountId, FolderId),
    /// Mail aus dem Postausgang löschen (M10).
    Outbox(i64),
}

/// Formular „Neuer Unterordner“ bzw. „Umbenennen“ im Ordnerbaum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderForm {
    pub folder: FolderId,
    pub rename: bool,
    pub name: String,
}

/// Bestätigungsknöpfe (auch für Tests).
pub const CONFIRM_DELETE: &str = "Endgültig löschen";
pub const CONFIRM_MOVE: &str = "Verschieben";
pub const CANCEL: &str = "Abbrechen";
pub const UNDO: &str = "Rückgängig";

/// Taste aus Iced als Kürzel in der Schreibweise der Hilfe.
pub fn shortcut_of(key: &Key, modifiers: Modifiers) -> Option<Shortcut> {
    let name = match key.as_ref() {
        Key::Character(c) => c.to_owned(),
        Key::Named(n) => match n {
            Named::Delete => "Entf".to_owned(),
            // Der Mac hat keine Entf-Taste: Dort ist die Rückschritt-Taste „Entf“ (Hilfe).
            Named::Backspace if cfg!(target_os = "macos") => "Entf".to_owned(),
            Named::Backspace => "Rückschritt".to_owned(),
            Named::Enter => "Enter".to_owned(),
            Named::Escape => "Esc".to_owned(),
            Named::Tab => "Tab".to_owned(),
            Named::Space => "Leertaste".to_owned(),
            Named::Home => "Pos1".to_owned(),
            Named::End => "Ende".to_owned(),
            Named::PageUp => "Bild↑".to_owned(),
            Named::PageDown => "Bild↓".to_owned(),
            Named::ArrowUp => "↑".to_owned(),
            Named::ArrowDown => "↓".to_owned(),
            Named::ArrowLeft => "←".to_owned(),
            Named::ArrowRight => "→".to_owned(),
            other => {
                let text = format!("{other:?}");
                text.strip_prefix('F')
                    .filter(|n| n.parse::<u8>().is_ok())
                    .map(|n| format!("F{n}"))?
            }
        },
        Key::Unidentified => return None,
    };
    Some(Shortcut {
        command: modifiers.command(),
        shift: modifiers.shift(),
        alt: modifiers.alt(),
        key: Shortcut::normalize_key(&name)?,
    })
}

/// Kopieren beim Ablegen: Strg, auf dem Mac Alt.
fn copy_modifier(m: Modifiers) -> bool {
    if cfg!(target_os = "macos") {
        m.alt()
    } else {
        m.control()
    }
}

impl Franko {
    pub(super) fn action_update(&mut self, msg: ActionMsg) -> Task<Message> {
        match msg {
            ActionMsg::Run(verb) => {
                let keys = self.list.selection();
                self.row_menu = None;
                self.overflow = false;
                self.prepare(verb, keys, Origin::List)
            }
            ActionMsg::RunOn(verb, keys, origin) => {
                self.row_menu = None;
                self.close_window_overflow(origin);
                self.prepare(verb, keys, origin)
            }
            ActionMsg::Button(index) => {
                self.overflow = false;
                let keys = self.list.selection();
                self.run_button(index, keys, Origin::List)
            }
            ActionMsg::ButtonOn(index, keys, origin) => {
                self.close_window_overflow(origin);
                self.run_button(index, keys, origin)
            }
            ActionMsg::WindowOverflow(window, open) => {
                if let Some(w) = self.mail_windows.get_mut(&window) {
                    w.overflow = open;
                }
                Task::none()
            }
            ActionMsg::Picked(verb, keys, origin, result) => match result {
                Ok(rows) => self.planned(&verb, keys, origin, &rows),
                Err(e) => {
                    tracing::error!(error = %e, "Auswahl nicht gelesen");
                    Task::none()
                }
            },
            ActionMsg::Applied(result) => self.applied(result),
            ActionMsg::Undo(step) => self.undo(step),
            ActionMsg::ToastExpired(serial) => {
                if self.toast.as_ref().is_some_and(|t| t.serial == serial) {
                    self.toast = None;
                }
                Task::none()
            }
            ActionMsg::ToastClose => {
                self.toast = None;
                Task::none()
            }
            ActionMsg::Confirm(yes) => {
                let Some(confirm) = self.confirm.take() else {
                    return Task::none();
                };
                if !yes {
                    return Task::none();
                }
                match confirm.pending {
                    Pending::Plan(plan, keys, origin) => self.execute(plan, &keys, origin),
                    Pending::Folder(account, action) => self.folder_action(account, action),
                    Pending::Outbox(id) => self.outbox_delete(id),
                    Pending::Empty(account, folder) => self.store_job(move |store| {
                        store
                            .queue_empty(&account, folder, unix_now())
                            .map_err(|e| e.to_string())?;
                        Ok(Applied {
                            accounts: [account].into(),
                            waiting: Vec::new(),
                        })
                    }),
                }
            }
            ActionMsg::RowMenu(key) => {
                self.row_menu = key;
                self.folder_menu = None;
                // Rechtsklick auf eine Zeile außerhalb der Auswahl wählt sie.
                match key {
                    Some(k) if !self.list.is_selected(k) => self.select_message(k),
                    _ => Task::none(),
                }
            }
            ActionMsg::CloseMenus => {
                self.column_menu = false;
                self.row_menu = None;
                self.folder_menu = None;
                self.account_menu = None;
                self.overflow = false;
                Task::none()
            }
            ActionMsg::Folder(folder, verb) => {
                self.folder_menu = None;
                self.folder_verb(folder, verb)
            }
            ActionMsg::AccountSeen(account) => {
                self.account_menu = None;
                // Nur Ordner mit ungelesenen Mails: Die übrigen brauchen keinen Auftrag am Server.
                let folders = self
                    .folders
                    .get(&account)
                    .map(|list| {
                        list.iter()
                            .filter(|f| f.info.selectable && f.unseen > 0)
                            .map(|f| f.id)
                            .collect()
                    })
                    .unwrap_or_default();
                self.mark_all_seen(account, folders)
            }
            ActionMsg::AllSeen(account, result) => self.all_seen(account, result),
            ActionMsg::FormName(name) => {
                if let Some(f) = self.folder_form.as_mut() {
                    f.name = name;
                }
                Task::none()
            }
            ActionMsg::FormCancel => {
                self.folder_form = None;
                Task::none()
            }
            ActionMsg::FormSubmit => self.submit_folder_form(),
            ActionMsg::Overflow(open) => {
                self.overflow = open;
                Task::none()
            }
            ActionMsg::Drag(msg) => self.drag_update(msg),
            ActionMsg::Rebind(command, text) => {
                self.settings.keys.insert(command, text);
                self.keymap = Keymap::new(&self.settings.keys);
                self.save_settings();
                Task::none()
            }
            ActionMsg::Toolbar(msg) => self.toolbar_update(msg),
        }
    }

    /// Verb eines Verschiebe-Knopfs.
    fn button_verb(&self, b: &MoveButton) -> Option<Verb> {
        Some(match &b.target {
            ButtonTarget::Role { role } => Verb::ToRole {
                role: (*role).into(),
                copy: b.copy,
                mark_read: b.mark_read,
            },
            ButtonTarget::Inbox => Verb::ToRole {
                role: Role::Inbox,
                copy: b.copy,
                mark_read: b.mark_read,
            },
            ButtonTarget::Folder { account, folder } => Verb::ToFolder {
                folder: self
                    .folders
                    .get(account)?
                    .iter()
                    .find(|f| f.info.name == *folder)?
                    .id,
                copy: b.copy,
                mark_read: b.mark_read,
                across: false,
            },
        })
    }

    /// Verschiebe-Knopf `index` auf die Mails `keys`.
    fn run_button(&mut self, index: usize, keys: Vec<i64>, origin: Origin) -> Task<Message> {
        let Some(b) = self.settings.toolbar.buttons.get(index).cloned() else {
            return Task::none();
        };
        match self.button_verb(&b) {
            Some(verb) => self.prepare(verb, keys, origin),
            None => self.show_toast(
                trf("Ziel von „{button}“ fehlt", &[("button", &b.label)]),
                None,
            ),
        }
    }

    /// Eine Aktion aus der Leiste eines Mail-Fensters schließt dessen „…“-Menü.
    fn close_window_overflow(&mut self, origin: Origin) {
        if let Origin::Window(window) = origin
            && let Some(w) = self.mail_windows.get_mut(&window)
        {
            w.overflow = false;
        }
    }

    /// Ist ein Verschiebe-Knopf für die Auswahl nutzbar? Mit konkretem Ordner nur, wenn alle
    /// ausgewählten Mails aus seinem Konto stammen. `Err` erklärt, warum nicht.
    pub fn button_state(&self, b: &MoveButton) -> Result<(), String> {
        self.button_state_for(b, &self.selection_accounts())
    }

    /// Wie [`Self::button_state`] für Mails aus den Konten `accounts` (Mail-Fenster: das Konto
    /// der angezeigten Mail).
    pub fn button_state_for(
        &self,
        b: &MoveButton,
        accounts: &BTreeSet<AccountId>,
    ) -> Result<(), String> {
        if accounts.is_empty() {
            return Err(tr("Keine Nachricht ausgewählt").to_owned());
        }
        if let ButtonTarget::Folder { account, .. } = &b.target {
            if accounts.iter().any(|a| a != account) {
                let name = self
                    .settings
                    .accounts
                    .iter()
                    .find(|a| a.id == *account)
                    .map_or(tr("einem anderen Konto"), |a| a.display_name.as_str());
                return Err(trf(
                    "Wirkt nur auf Mails von {account}",
                    &[("account", &name)],
                ));
            }
            if self.button_verb(b).is_none() {
                return Err(tr("Zielordner gibt es nicht mehr").to_owned());
            }
        }
        Ok(())
    }

    /// Konten der ausgewählten Mails (soweit ihre Zeilen geladen sind).
    pub fn selection_accounts(&self) -> BTreeSet<AccountId> {
        let keys = self.list.selection();
        let mut out = BTreeSet::new();
        for id in self.list.mails_of(&keys) {
            let folder = self
                .list
                .rows
                .get(&id)
                .map(MessageSummary::shown_folder)
                .or_else(|| self.find_summary(id).map(|s| s.shown_folder()));
            if let Some((account, _)) = folder.and_then(|f| self.folder_by_id(f)) {
                out.insert(account.clone());
            }
        }
        out
    }

    /// Liest die Zeilen der betroffenen Mails (frische Flags), dann geht es mit [`planned`] weiter.
    fn prepare(&mut self, verb: Verb, keys: Vec<i64>, origin: Origin) -> Task<Message> {
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        let ids = match origin {
            Origin::List => self.list.mails_of(&keys),
            Origin::Window(_) => keys.clone(),
        };
        if ids.is_empty() {
            return Task::none();
        }
        Task::perform(
            engines::blocking(move || store.summaries(&ids).map_err(|e| e.to_string())),
            move |r| Message::Action(ActionMsg::Picked(verb, keys, origin, r)),
        )
    }

    fn planned(
        &mut self,
        verb: &Verb,
        keys: Vec<i64>,
        origin: Origin,
        rows: &[MessageSummary],
    ) -> Task<Message> {
        let picked: Vec<Picked> = rows
            .iter()
            .filter_map(|s| {
                let folder = s.shown_folder();
                let (account, _) = self.folder_by_id(folder)?;
                Some(Picked {
                    id: s.id,
                    account: account.clone(),
                    folder,
                    flags: s.flags.clone(),
                })
            })
            .collect();
        let info = |id: FolderId| {
            self.folder_by_id(id)
                .map(|(a, f)| (a.clone(), f.display_name()))
        };
        let plan = plan::plan(
            verb,
            &picked,
            &Folders {
                roles: &self.roles,
                info: &info,
            },
        );
        if plan.ops.is_empty() {
            return self.show_toast(plan.text, None);
        }
        if let Some(text) = plan.confirm.clone() {
            let button = if matches!(verb, Verb::ToFolder { .. }) {
                CONFIRM_MOVE
            } else {
                CONFIRM_DELETE
            };
            self.confirm = Some(Confirm {
                text,
                button: tr(button).to_owned(),
                pending: Pending::Plan(plan, keys, origin),
            });
            return Task::none();
        }
        self.execute(plan, &keys, origin)
    }

    /// Führt einen Plan aus: Auswahl weiterrücken, Rückgängig-Schritt und Hinweisleiste, dann in
    /// Cache und Warteschlange schreiben.
    fn execute(&mut self, plan: Plan, keys: &[i64], origin: Origin) -> Task<Message> {
        let mut tasks = Vec::new();
        match origin {
            Origin::List => {
                let shown = &self.list.folders;
                let leaving: Vec<i64> = plan
                    .ops
                    .iter()
                    .filter(|op| match op {
                        Op::Move { target, .. } => !shown.contains(target),
                        Op::Copy { .. } => false,
                        Op::Expunge { .. } => true,
                        Op::Transfer { trash, .. } => trash.is_some(),
                    })
                    .map(Op::id)
                    .collect();
                if !leaving.is_empty() {
                    tasks.push(self.select_after(keys, leaving));
                }
            }
            Origin::Window(window) => {
                let shown = self
                    .mail_windows
                    .get(&window)
                    .and_then(|w| w.reader.summary.as_ref())
                    .map(|s| (s.id, s.shown_folder()));
                let leaves = shown.is_some_and(|(id, folder)| {
                    plan.ops
                        .iter()
                        .any(|op| op.id() == id && op.removes(folder))
                });
                if leaves {
                    let has_next = self
                        .mail_windows
                        .get(&window)
                        .is_some_and(|w| w.neighbour(1).is_some());
                    tasks.push(if has_next {
                        self.window_step(window, 1)
                    } else {
                        window::close(window)
                    });
                }
            }
        }
        let undo = self.undo.push(plan.text.clone(), plan.undo.clone());
        tasks.push(self.show_toast(plan.text.clone(), undo));
        let ops = plan.ops;
        tasks.push(self.store_job(move |store| apply(store, &ops, unix_now())));
        Task::batch(tasks)
    }

    /// Nach dem Entfernen: die Mails `leaving` sofort aus der Liste nehmen und die nächste nicht
    /// ausgewählte Zeile wählen (sonst die vorige) – in einem Schritt, damit nie die alte Mail
    /// noch dasteht, während schon die nächste gewählt ist.
    fn select_after(&mut self, keys: &[i64], leaving: Vec<i64>) -> Task<Message> {
        let ids = self.list.ids.clone();
        let gone: BTreeSet<i64> = keys.iter().copied().collect();
        let last = keys.iter().filter_map(|k| self.list.index_of(*k)).max();
        let first = keys.iter().filter_map(|k| self.list.index_of(*k)).min();
        let next = last
            .and_then(|i| {
                ids[i + 1..].iter().find(|id| {
                    !gone.contains(id)
                        && self.list.parent_of(**id).is_none_or(|p| !gone.contains(&p))
                })
            })
            .or_else(|| first.and_then(|i| ids[..i].iter().rev().find(|id| !gone.contains(id))))
            .copied();
        self.list.marked.clear();
        let (row_height, member_height) = (self.row_height(), self.member_height());
        self.list.hide(leaving, row_height, member_height);
        match next {
            Some(id) => self.select_message(id),
            None => {
                self.list.selected = None;
                self.preview = None;
                self.conversation = None;
                Task::none()
            }
        }
    }

    /// Schreibt im Hintergrund in den Cache und meldet [`ActionMsg::Applied`]. Nach allen
    /// vorher ausgelösten Aktionen, nie vor ihnen ([`engines::Writer`]).
    fn store_job(
        &self,
        job: impl FnOnce(&Store) -> Result<Applied, String> + Send + 'static,
    ) -> Task<Message> {
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        Task::perform(self.writer.write(move || job(&store)), |r| {
            Message::Action(ActionMsg::Applied(r))
        })
    }

    fn applied(&mut self, result: Result<Applied, String>) -> Task<Message> {
        // Was ab jetzt geladen wird, zeigt den geschriebenen Stand: Ausgeblendetes kommt mit dem
        // Neuladen zurück, falls es doch noch da ist (Fehler, Rückgängig).
        self.list.unhide();
        let applied = match result {
            Ok(a) => a,
            Err(e) => {
                tracing::error!(error = %e, "Aktion nicht gespeichert");
                return Task::batch([
                    self.show_toast(trf("Nicht ausgeführt: {error}", &[("error", &e)]), None),
                    self.reload_list(true),
                ]);
            }
        };
        for (op, folder, uid) in applied.waiting {
            if let Some(engine) = self.engines.get(op.account()) {
                engine.send(EngineCommand::FetchBody(folder, uid));
            }
            self.waiting.push((op, folder, uid));
        }
        let mut tasks = Vec::new();
        for account in applied.accounts {
            if let Some(engine) = self.engines.get(&account) {
                engine.send(EngineCommand::QueueChanged);
            }
            tasks.push(self.load_folders(account));
        }
        tasks.push(self.reload_list(true));
        // Gelesen/markiert in Vorschau und Fenstern aktuell halten.
        for pane in self.panes() {
            if let Some(r) = self.reader(pane) {
                let id = r.id;
                if !reader::is_thread(id) {
                    tasks.push(self.refresh_summary(pane, id));
                }
            }
        }
        Task::batch(tasks)
    }

    /// „Alle als gelesen markieren“ für Ordner eines Kontos: im Cache sofort, am Server über die
    /// Warteschlange; danach Hinweisleiste mit Rückgängig.
    fn mark_all_seen(&mut self, account: AccountId, folders: Vec<FolderId>) -> Task<Message> {
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        let id = account.clone();
        Task::perform(
            self.writer.write(move || {
                let mut marked = Vec::new();
                for folder in folders {
                    let ids = store
                        .queue_mark_all_seen(&account, folder, unix_now())
                        .map_err(|e| e.to_string())?;
                    marked.extend(ids.into_iter().flatten().map(|id| (folder, id)));
                }
                Ok(marked)
            }),
            move |r| Message::Action(ActionMsg::AllSeen(id.clone(), r)),
        )
    }

    /// Rückgängig entfernt `\Seen` wieder, aber nur an den Mails, die vorher ungelesen waren.
    fn all_seen(
        &mut self,
        account: AccountId,
        result: Result<Vec<(FolderId, i64)>, String>,
    ) -> Task<Message> {
        let marked = match &result {
            Ok(marked) => marked.clone(),
            Err(_) => Vec::new(),
        };
        let applied = self.applied(result.map(|_| Applied {
            accounts: [account.clone()].into(),
            waiting: Vec::new(),
        }));
        if marked.is_empty() {
            return applied;
        }
        let text = trf(
            "{count} als gelesen markiert",
            &[("count", &plan::message_count(marked.len()))],
        );
        let undo = marked
            .into_iter()
            .map(|(folder, id)| Op::Move {
                account: account.clone(),
                id,
                target: folder,
                add: Vec::new(),
                remove: vec![plan::SEEN.to_owned()],
            })
            .collect();
        let step = self.undo.push(text.clone(), undo);
        Task::batch([applied, self.show_toast(text, step)])
    }

    /// Liest die Zeile einer angezeigten Mail neu (Flags nach einer Aktion).
    fn refresh_summary(&self, pane: super::Pane, id: i64) -> Task<Message> {
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        Task::perform(
            engines::blocking(move || store.summary(id).map_err(|e| e.to_string())),
            move |r| match r {
                Ok(Some(s)) => Message::SummaryRefreshed(pane, Box::new(s)),
                _ => Message::Noop,
            },
        )
    }

    /// Die Engine hat einen Inhalt geholt: wartende Übertragungen nachholen.
    pub(super) fn transfers_body_arrived(
        &mut self,
        folder: FolderId,
        uid: u32,
        found: bool,
    ) -> Task<Message> {
        let (ready, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waiting)
            .into_iter()
            .partition(|(_, f, u)| *f == folder && *u == uid);
        self.waiting = rest;
        if ready.is_empty() {
            return Task::none();
        }
        if !found {
            return self.show_toast(
                tr("Inhalt nicht verfügbar – nicht in das andere Konto übertragen").to_owned(),
                None,
            );
        }
        let ops: Vec<Op> = ready.into_iter().map(|(op, _, _)| op).collect();
        self.store_job(move |store| apply(store, &ops, unix_now()))
    }

    fn undo(&mut self, step: Option<u64>) -> Task<Message> {
        let step = match step {
            Some(id) => self.undo.take(id),
            None => self.undo.pop(),
        };
        let Some(step) = step else {
            return Task::none();
        };
        let text = trf("Rückgängig: {action}", &[("action", &step.text)]);
        let ops = step.items;
        Task::batch([
            self.show_toast(text, None),
            self.store_job(move |store| apply(store, &ops, unix_now())),
        ])
    }

    /// Rückfrage vor dem Löschen einer ungesendeten Mail (nicht umkehrbar).
    pub(super) fn confirm_outbox_delete(&mut self, id: i64, subject: &str) -> Task<Message> {
        let subject = if subject.trim().is_empty() {
            tr("(kein Betreff)")
        } else {
            subject.trim()
        };
        self.confirm = Some(Confirm {
            text: trf(
                "„{subject}“ wurde noch nicht gesendet. Endgültig löschen?",
                &[("subject", &subject)],
            ),
            button: tr("Löschen").to_owned(),
            pending: Pending::Outbox(id),
        });
        Task::none()
    }

    pub(super) fn show_toast(&mut self, text: String, undo: Option<u64>) -> Task<Message> {
        self.toast_serial += 1;
        let serial = self.toast_serial;
        self.toast = Some(Toast {
            serial,
            text,
            undo,
            outbox: None,
        });
        Task::perform(
            async { tokio::time::sleep(Duration::from_secs(TOAST_SECS)).await },
            move |()| Message::Action(ActionMsg::ToastExpired(serial)),
        )
    }

    // --------------------------------------------------------------------------------------------
    // Tastatur

    /// Befehl zu einer Taste (nach der Belegung aus den Einstellungen).
    pub fn command_for(&self, key: &Key, modifiers: Modifiers) -> Option<Command> {
        self.keymap.lookup(&shortcut_of(key, modifiers)?)
    }

    /// Führt einen Befehl im Hauptfenster aus.
    pub(super) fn run_command(&mut self, command: Command) -> Task<Message> {
        let run = |s: &mut Self, verb| s.action_update(ActionMsg::Run(verb));
        match command {
            Command::Archive => run(self, Verb::Archive),
            Command::Spam => {
                if self.viewing_junk() {
                    run(self, Verb::NotSpam)
                } else {
                    run(self, Verb::Spam)
                }
            }
            Command::NotSpam => run(self, Verb::NotSpam),
            Command::Delete => run(self, Verb::Delete),
            Command::DeleteForever => run(self, Verb::DeleteForever),
            Command::ToggleSeen => {
                if self.list.multiple() {
                    run(self, Verb::ToggleSeen)
                } else {
                    self.update(Message::ToggleSeen)
                }
            }
            Command::ToggleFlag => run(self, Verb::ToggleFlag),
            Command::Undo => self.undo(None),
            Command::SelectAll => {
                self.list.select_all();
                self.focus = Area::List;
                Task::none()
            }
            Command::Search => self.search_update(super::SearchMsg::Focus),
            Command::ToggleFolderPane => self.layout_update(super::LayoutMsg::ToggleFolderPane),
            Command::Refresh => self.refresh(self.list.source),
            Command::NewMail => self.new_mail(),
            Command::Reply => self.respond(Kind::Reply, Pane::Preview),
            Command::ReplyAll => self.respond(Kind::ReplyAll, Pane::Preview),
            Command::Forward => self.respond(Kind::Forward, Pane::Preview),
            other => match other.move_button() {
                Some(n) => {
                    let index = self.settings.toolbar.visible().nth(n).map(|(i, _)| i);
                    match index {
                        Some(index) => self.action_update(ActionMsg::Button(index)),
                        None => Task::none(),
                    }
                }
                None => Task::none(),
            },
        }
    }

    /// Befehl im Mail-Fenster (Aktionen wirken auf die angezeigte Mail).
    pub(super) fn window_command(&mut self, window: window::Id, command: Command) -> Task<Message> {
        let Some(id) = self.mail_windows.get(&window).map(|w| w.reader.id) else {
            return Task::none();
        };
        let verb = match command {
            Command::Archive => Verb::Archive,
            Command::Spam => Verb::Spam,
            Command::NotSpam => Verb::NotSpam,
            Command::Delete => Verb::Delete,
            Command::DeleteForever => Verb::DeleteForever,
            Command::ToggleSeen => return self.toggle_seen(id),
            Command::ToggleFlag => Verb::ToggleFlag,
            Command::Undo => return self.undo(None),
            Command::NewMail => return self.new_mail(),
            Command::Reply => return self.respond(Kind::Reply, Pane::Window(window)),
            Command::ReplyAll => return self.respond(Kind::ReplyAll, Pane::Window(window)),
            Command::Forward => return self.respond(Kind::Forward, Pane::Window(window)),
            // Alt+1…9: die sichtbaren Verschiebe-Knöpfe, wie im Hauptfenster.
            other => {
                return match other
                    .move_button()
                    .and_then(|n| self.settings.toolbar.visible().nth(n))
                {
                    Some((index, _)) => self.action_update(ActionMsg::ButtonOn(
                        index,
                        vec![id],
                        Origin::Window(window),
                    )),
                    None => Task::none(),
                };
            }
        };
        self.prepare(verb, vec![id], Origin::Window(window))
    }

    /// Zeigt die Liste gerade Spam (Rolle oder ein Spam-Ordner)?
    pub fn viewing_junk(&self) -> bool {
        self.viewing_role(Role::Junk)
    }

    /// Zeigt die Liste gerade eine Rolle (gemeinsam, je Konto oder einen ihrer Ordner)?
    pub fn viewing_role(&self, role: Role) -> bool {
        match self.list.source {
            Source::Shared(r) | Source::Role(_, r) => r == role,
            Source::Folder(id) => self.folder_by_id(id).is_some_and(|(account, f)| {
                self.roles
                    .get(account)
                    .is_some_and(|r| r.role_of(f) == role)
            }),
        }
    }

    // --------------------------------------------------------------------------------------------
    // Ordner

    fn folder_verb(&mut self, folder: FolderId, verb: FolderVerb) -> Task<Message> {
        let Some((account, f)) = self.folder_by_id(folder) else {
            return Task::none();
        };
        let (account, name, display) = (account.clone(), f.info.name.clone(), f.display_name());
        match verb {
            FolderVerb::NewSubfolder => {
                self.folder_form = Some(FolderForm {
                    folder,
                    rename: false,
                    name: String::new(),
                });
                Task::none()
            }
            FolderVerb::Rename => {
                self.folder_form = Some(FolderForm {
                    folder,
                    rename: true,
                    name: display,
                });
                Task::none()
            }
            FolderVerb::Delete => {
                self.confirm = Some(Confirm {
                    text: trf(
                        "Ordner „{folder}“ mit allen Mails und Unterordnern löschen? Das lässt \
                         sich nicht rückgängig machen.",
                        &[("folder", &display)],
                    ),
                    button: tr("Ordner löschen").to_owned(),
                    pending: Pending::Folder(account, Action::DeleteFolder { name }),
                });
                Task::none()
            }
            FolderVerb::Subscribe(on) => {
                self.folder_action(account, Action::Subscribe { name, on })
            }
            FolderVerb::MarkAllSeen => self.mark_all_seen(account, vec![folder]),
            FolderVerb::Empty => {
                self.confirm = Some(Confirm {
                    text: trf(
                        "Alle Mails in „{folder}“ endgültig löschen? Das lässt sich nicht \
                         rückgängig machen.",
                        &[("folder", &display)],
                    ),
                    button: tr("Leeren").to_owned(),
                    pending: Pending::Empty(account, folder),
                });
                Task::none()
            }
        }
    }

    fn folder_action(&self, account: AccountId, action: Action) -> Task<Message> {
        self.store_job(move |store| {
            store
                .enqueue(&account, &action, unix_now())
                .map_err(|e| e.to_string())?;
            Ok(Applied {
                accounts: [account].into(),
                waiting: Vec::new(),
            })
        })
    }

    /// Abonniert mehrere Ordner eines Kontos.
    pub(super) fn subscribe_all(&self, account: AccountId, names: Vec<String>) -> Task<Message> {
        self.store_job(move |store| {
            for name in names {
                store
                    .enqueue(&account, &Action::Subscribe { name, on: true }, unix_now())
                    .map_err(|e| e.to_string())?;
            }
            Ok(Applied {
                accounts: [account].into(),
                waiting: Vec::new(),
            })
        })
    }

    fn submit_folder_form(&mut self) -> Task<Message> {
        let Some(form) = self.folder_form.take() else {
            return Task::none();
        };
        let Some((account, f)) = self.folder_by_id(form.folder) else {
            return Task::none();
        };
        let leaf = form.name.trim();
        let delimiter = f.info.delimiter;
        if leaf.is_empty() || delimiter.is_some_and(|d| leaf.contains(d)) {
            self.folder_form = Some(form);
            return Task::none();
        }
        let encoded = encode_mutf7(leaf);
        let name = f.info.name.clone();
        let action = if form.rename {
            let parent = parent_of(&name, delimiter);
            let to = match (parent, delimiter) {
                (Some(p), Some(d)) => format!("{p}{d}{encoded}"),
                _ => encoded,
            };
            if to == name {
                return Task::none();
            }
            // Zugeklappt bleibt zugeklappt, auch die Unterordner.
            let account = account.clone();
            if let Some(a) = self.settings.account_mut(&account) {
                let shut = std::mem::take(&mut a.folders.collapsed);
                a.folders.collapsed = shut
                    .into_iter()
                    .map(|n| match n.strip_prefix(name.as_str()) {
                        Some(rest)
                            if rest.is_empty()
                                || delimiter.is_some_and(|d| rest.starts_with(d)) =>
                        {
                            format!("{to}{rest}")
                        }
                        _ => n,
                    })
                    .collect();
                self.save_settings();
            }
            return self.folder_action(account, Action::RenameFolder { from: name, to });
        } else {
            let to = match delimiter {
                Some(d) => format!("{name}{d}{encoded}"),
                None => encoded,
            };
            Action::CreateFolder { name: to }
        };
        self.folder_action(account.clone(), action)
    }

    // --------------------------------------------------------------------------------------------
    // Drag & Drop

    fn drag_update(&mut self, msg: DragMsg) -> Task<Message> {
        match msg {
            DragMsg::PressRow(key) => {
                self.row_menu = None;
                self.folder_menu = None;
                self.focus = Area::List;
                let m = self.modifiers;
                let task = if m.command() {
                    self.list.toggle_marked(key);
                    self.show_selection()
                } else if m.shift() {
                    self.list.select_range(key);
                    self.show_selection()
                } else if self.list.multiple() && self.list.is_selected(key) {
                    // Ziehen der ganzen Auswahl; ein Klick wählt beim Loslassen nur diese Zeile.
                    Task::none()
                } else {
                    self.select_message(key)
                };
                self.drag.press(Dragged::Row(key));
                task
            }
            DragMsg::Pressed => {
                if self.drag.pressed().is_none()
                    && let Some(Source::Folder(id)) = self.drag.over
                {
                    self.drag.press(Dragged::Folder(id));
                }
                Task::none()
            }
            DragMsg::Moved(x, y) => {
                self.drag.moved(x, y);
                Task::none()
            }
            DragMsg::Enter(target) => {
                self.drag.enter(target);
                Task::none()
            }
            DragMsg::Exit(target) => {
                self.drag.exit(target);
                Task::none()
            }
            DragMsg::Released => match self.drag.release() {
                Release::Click(Dragged::Row(key)) => {
                    let m = self.modifiers;
                    if !m.command() && !m.shift() && self.list.multiple() {
                        self.list.select_single(key);
                        self.select_message(key)
                    } else {
                        Task::none()
                    }
                }
                Release::Click(Dragged::Folder(_)) | Release::Nothing => Task::none(),
                Release::Drop(Dragged::Row(key), target) => {
                    let keys = if self.list.is_selected(key) {
                        self.list.selection()
                    } else {
                        vec![key]
                    };
                    let copy = copy_modifier(self.modifiers);
                    match self.drop_verb(target, copy) {
                        Some(verb) => self.prepare(verb, keys, Origin::List),
                        None => Task::none(),
                    }
                }
                Release::Drop(Dragged::Folder(folder), Source::Folder(parent)) => {
                    self.move_folder(folder, parent)
                }
                Release::Drop(Dragged::Folder(_), _) => Task::none(),
            },
        }
    }

    /// Ablegen auf ein Ziel der Ordnerleiste: Rolle = Standardziel, sonst der Ordner.
    pub fn drop_verb(&self, target: Source, copy: bool) -> Option<Verb> {
        match target {
            Source::Shared(role) => Some(Verb::ToRole {
                role,
                copy,
                mark_read: false,
            }),
            Source::Role(index, role) => {
                let account = &self.settings.accounts.get(index)?.id;
                Some(Verb::ToFolder {
                    folder: self.roles.get(account)?.target(role)?,
                    copy,
                    mark_read: false,
                    across: true,
                })
            }
            Source::Folder(folder) => Some(Verb::ToFolder {
                folder,
                copy,
                mark_read: false,
                across: true,
            }),
        }
    }

    /// Ordner im Baum umhängen (nur innerhalb eines Kontos, nicht in sich selbst).
    fn move_folder(&self, folder: FolderId, parent: FolderId) -> Task<Message> {
        let (Some((a, f)), Some((b, p))) = (self.folder_by_id(folder), self.folder_by_id(parent))
        else {
            return Task::none();
        };
        let Some(d) = f.info.delimiter else {
            return Task::none();
        };
        let (from, under) = (&f.info.name, &p.info.name);
        if a != b || folder == parent || under.starts_with(&format!("{from}{d}")) {
            return Task::none();
        }
        let (leaf, _) = leaf_and_depth(from, Some(d));
        let to = format!("{under}{d}{leaf}");
        if &to == from {
            return Task::none();
        }
        self.folder_action(
            a.clone(),
            Action::RenameFolder {
                from: from.clone(),
                to,
            },
        )
    }

    /// Nach Strg/Shift-Klick: bei einer Zeile ihre Vorschau, bei mehreren „N ausgewählt“.
    fn show_selection(&mut self) -> Task<Message> {
        if self.list.multiple() {
            return Task::none();
        }
        match self.list.selected {
            Some(id) => self.select_message(id),
            None => {
                self.preview = None;
                self.conversation = None;
                Task::none()
            }
        }
    }

    /// Shift+↑/↓: Auswahl erweitern.
    pub(super) fn extend_selection(&mut self, delta: isize) -> Task<Message> {
        let Some(next) = self.list.neighbour(delta) else {
            return Task::none();
        };
        self.list.select_range(next);
        self.show_selection()
    }

    // --------------------------------------------------------------------------------------------
    // Aktionsleiste (Einstellungen)

    fn toolbar_update(&mut self, msg: ToolbarMsg) -> Task<Message> {
        let buttons = &mut self.settings.toolbar.buttons;
        match msg {
            ToolbarMsg::Add => buttons.push(MoveButton::default()),
            ToolbarMsg::Remove(i) if i < buttons.len() => {
                buttons.remove(i);
            }
            ToolbarMsg::Up(i) if i > 0 && i < buttons.len() => buttons.swap(i, i - 1),
            ToolbarMsg::Down(i) if i + 1 < buttons.len() => buttons.swap(i, i + 1),
            ToolbarMsg::Label(i, text) => {
                if let Some(b) = buttons.get_mut(i) {
                    b.label = text;
                }
            }
            ToolbarMsg::Icon(i, icon) => {
                if let Some(b) = buttons.get_mut(i) {
                    b.icon = icon.name().to_owned();
                }
            }
            ToolbarMsg::Target(i, target) => {
                if let Some(b) = buttons.get_mut(i) {
                    b.target = target.0;
                }
            }
            ToolbarMsg::Copy(i, on) => {
                if let Some(b) = buttons.get_mut(i) {
                    b.copy = on;
                }
            }
            ToolbarMsg::MarkRead(i, on) => {
                if let Some(b) = buttons.get_mut(i) {
                    b.mark_read = on;
                }
            }
            ToolbarMsg::ShowLabel(i, on) => {
                if let Some(b) = buttons.get_mut(i) {
                    b.show_label = on;
                }
            }
            ToolbarMsg::Hidden(i, on) => {
                if let Some(b) = buttons.get_mut(i) {
                    b.hidden = on;
                }
            }
            ToolbarMsg::Open(i) => {
                self.toolbar_open = i;
                self.icon_search.clear();
                return Task::none();
            }
            ToolbarMsg::IconSearch(text) => {
                self.icon_search = text;
                return Task::none();
            }
            ToolbarMsg::Remove(_) | ToolbarMsg::Up(_) | ToolbarMsg::Down(_) => {
                return Task::none();
            }
        }
        self.save_settings();
        Task::none()
    }
}

/// Elternordner eines Ordnernamens.
fn parent_of(name: &str, delimiter: Option<char>) -> Option<&str> {
    let d = delimiter?;
    name.rfind(d).map(|i| &name[..i])
}

/// Schreibt die Schritte eines Plans in Cache und Warteschlange.
fn apply(store: &Store, ops: &[Op], now: i64) -> Result<Applied, String> {
    let err = |e: franko_store::StoreError| e.to_string();
    let mut out = Applied::default();
    for op in ops {
        match op {
            Op::Move {
                account,
                id,
                target,
                add,
                remove,
            } => {
                store
                    .queue_move(account, *id, *target, add, remove, now)
                    .map_err(err)?;
                out.accounts.insert(account.clone());
            }
            Op::Copy {
                account,
                id,
                target,
            } => {
                store.queue_copy(account, *id, *target, now).map_err(err)?;
                out.accounts.insert(account.clone());
            }
            Op::Expunge { account, id } => {
                store.queue_expunge(account, *id, now).map_err(err)?;
                out.accounts.insert(account.clone());
            }
            Op::Transfer {
                account,
                id,
                to,
                target,
                flags,
                trash,
            } => {
                if store
                    .queue_transfer(to, *id, *target, flags, now)
                    .map_err(err)?
                {
                    out.accounts.insert(to.clone());
                    if let Some(trash) = trash {
                        store
                            .queue_move(account, *id, *trash, &[], &[], now)
                            .map_err(err)?;
                        out.accounts.insert(account.clone());
                    }
                } else if let Some(s) = store.summary(*id).map_err(err)? {
                    out.waiting.push((op.clone(), s.folder, s.uid));
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_from_iced_read_like_the_help() {
        let k = |c: &str| Key::Character(c.into());
        assert_eq!(
            shortcut_of(&k("a"), Modifiers::empty())
                .unwrap()
                .to_string(),
            "A"
        );
        assert_eq!(
            shortcut_of(&k("1"), Modifiers::ALT).unwrap().to_string(),
            "Alt+1"
        );
        assert_eq!(
            shortcut_of(&Key::Named(Named::Delete), Modifiers::SHIFT)
                .unwrap()
                .to_string(),
            "Shift+Entf"
        );
        assert_eq!(
            shortcut_of(&Key::Named(Named::F5), Modifiers::empty())
                .unwrap()
                .to_string(),
            "F5"
        );
        assert_eq!(parent_of("Projekte/Franko", Some('/')), Some("Projekte"));
        assert_eq!(parent_of("Projekte", Some('/')), None);
    }
}
