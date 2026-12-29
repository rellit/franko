//! Sonderordner-Rollen (M07): Zuordnung ändern, gemeinsame Ansicht, am Server markieren,
//! Kontextmenü eines Kontos.

use franko_core::action::Action;
use franko_core::roles::SpecialRole;
use franko_imap::sync::EngineCommand;
use franko_store::FolderId;
use iced::Task;

use super::{Franko, Message, unix_now};
use crate::folders::{self, AccountRoles, Role};
use crate::sync as engines;
use crate::ui::settings_window::Page;

#[derive(Debug, Clone)]
pub enum RoleMsg {
    /// Ordner einer Rolle an- oder abhaken (Konto-Index, Rolle, Ordnername).
    Source(usize, SpecialRole, String, bool),
    /// Standardziel wählen.
    Target(usize, SpecialRole, String),
    /// „Weiteren Ordner zuordnen“: Auswahl der Rolle bzw. des Ordners, dann zuordnen.
    PickRole(SpecialRole),
    PickFolder(String),
    Assign(usize),
    /// Zugeordnete Ordner nicht doppelt zeigen.
    HideAssigned(usize, bool),
    /// Standardziele am Server markieren (Opt-in).
    MarkOnServer(usize, bool),
    /// Hauptschalter der gemeinsamen Ansicht (Seite „Allgemein“, F5).
    SharedOn(bool),
    /// Rolle im Bereich „Gemeinsam“ zeigen.
    Shared(SpecialRole, bool),
    /// Gemeinsamen Posteingang zeigen.
    SharedInbox(bool),
    /// Konto (Index) gehört zur gemeinsamen Ansicht.
    InShared(usize, bool),
    /// Kontextmenü eines Kontos öffnen/schließen.
    Menu(Option<usize>),
    /// Kontextmenü: Alle Ordner anzeigen.
    ShowAll(usize),
    /// Kontoseite: alle nicht abonnierten Ordner abonnieren.
    SubscribeAll(usize),
    /// Kontextmenü: Sonderordner …
    Open(usize),
    /// Markieren am Server in die Warteschlange gestellt.
    Queued(usize, Result<(), String>),
}

/// Zustand des Formulars „Weiteren Ordner zuordnen“.
#[derive(Debug, Clone, Default)]
pub struct AssignForm {
    pub role: Option<SpecialRole>,
    pub folder: Option<String>,
}

impl Franko {
    pub(super) fn roles_update(&mut self, msg: RoleMsg) -> Task<Message> {
        match msg {
            RoleMsg::Source(i, role, folder, on) => self.change_roles(i, |s, current| {
                if let Some(r) = current.entry(role) {
                    s.set_source(&r.resolved, &folder, on);
                }
            }),
            RoleMsg::Target(i, role, folder) => self.change_roles(i, |s, current| {
                if let Some(r) = current.entry(role) {
                    s.set_target(&r.resolved, &folder);
                }
            }),
            RoleMsg::PickRole(role) => {
                self.assign.role = Some(role);
                Task::none()
            }
            RoleMsg::PickFolder(folder) => {
                self.assign.folder = Some(folder);
                Task::none()
            }
            RoleMsg::Assign(i) => {
                let (Some(role), Some(folder)) = (self.assign.role, self.assign.folder.take())
                else {
                    return Task::none();
                };
                self.change_roles(i, |s, current| {
                    if let Some(r) = current.entry(role) {
                        s.set_source(&r.resolved, &folder, true);
                    }
                })
            }
            RoleMsg::HideAssigned(i, on) => self.change_roles(i, |s, _| s.hide_assigned = on),
            RoleMsg::MarkOnServer(i, on) => self.change_roles(i, |s, _| s.mark_on_server = on),
            RoleMsg::SharedOn(on) => {
                self.settings.shared.enabled = on;
                self.shared_changed()
            }
            RoleMsg::Shared(role, on) => {
                let roles = &mut self.settings.shared.roles;
                roles.retain(|r| *r != role);
                if on {
                    roles.push(role);
                }
                self.shared_changed()
            }
            RoleMsg::SharedInbox(on) => {
                self.settings.shared.inbox = on;
                self.shared_changed()
            }
            RoleMsg::InShared(i, on) => {
                let Some(account) = self.settings.accounts.get_mut(i) else {
                    return Task::none();
                };
                account.in_shared = on;
                self.shared_changed()
            }
            RoleMsg::Menu(account) => {
                self.account_menu = account;
                if account.is_some() {
                    self.folder_menu = None;
                }
                Task::none()
            }
            RoleMsg::ShowAll(i) => {
                self.account_menu = None;
                self.change_roles(i, |s, _| s.show_all = !s.show_all)
            }
            RoleMsg::SubscribeAll(i) => {
                let Some(account) = self.settings.accounts.get(i) else {
                    return Task::none();
                };
                let names = self
                    .optional_folders(&account.id)
                    .filter(|f| !f.info.subscribed)
                    .map(|f| f.info.name.clone())
                    .collect();
                self.subscribe_all(account.id.clone(), names)
            }
            RoleMsg::Open(i) => {
                self.account_menu = None;
                self.settings_page = Page::Folders(i);
                self.update(Message::OpenSettings)
            }
            RoleMsg::Queued(i, result) => {
                if let Err(e) = result {
                    tracing::error!(error = %e, "Sonderordner nicht vorgemerkt");
                    return Task::none();
                }
                if let Some(engine) = self
                    .settings
                    .accounts
                    .get(i)
                    .and_then(|a| self.engines.get(&a.id))
                {
                    engine.send(EngineCommand::QueueChanged);
                }
                Task::none()
            }
        }
    }

    /// Ordner, die nur mit Abo in der Ordnerleiste stehen: auswählbar und ohne Rolle.
    pub(super) fn optional_folders(
        &self,
        account: &franko_core::account::AccountId,
    ) -> impl Iterator<Item = &franko_store::Folder> {
        let roles = self.roles.get(account);
        self.folders
            .get(account)
            .into_iter()
            .flatten()
            .filter(move |f| f.info.selectable && !roles.is_some_and(|r| r.of.contains_key(&f.id)))
    }

    /// Nach einer Änderung der gemeinsamen Ansicht: speichern, zur Startansicht wechseln, wenn
    /// die gewählte verschwunden ist, sonst die Liste neu laden, wenn sich ihre Ordner ändern
    /// (ein Konto ist dazugekommen oder nicht mehr dabei).
    fn shared_changed(&mut self) -> Task<Message> {
        self.save_settings();
        let before = self.list.source;
        let task = self.ensure_source();
        if self.list.source == before && self.source_folders(before) != self.list.folders {
            return Task::batch([task, self.reload_list(true)]);
        }
        task
    }

    /// Ändert die Ordner-Einstellungen eines Kontos, speichert, rechnet die Rollen neu und lädt
    /// die Liste, wenn sich ihre Ordner ändern. Mit „am Server markieren“ wandern Ziele ohne
    /// passendes Attribut in die Warteschlange.
    fn change_roles(
        &mut self,
        index: usize,
        change: impl FnOnce(&mut franko_core::roles::FolderSettings, &AccountRoles),
    ) -> Task<Message> {
        let Some(account) = self.settings.accounts.get(index) else {
            return Task::none();
        };
        let id = account.id.clone();
        let current = self.roles.get(&id).cloned().unwrap_or_default();
        if let Some(account) = self.settings.accounts.get_mut(index) {
            change(&mut account.folders, &current);
        }
        self.save_settings();
        self.index_folders();
        let mut tasks = vec![self.mark_targets(index)];
        if self.source_folders(self.list.source) != self.list.folders {
            tasks.push(self.reload_list(true));
        }
        Task::batch(tasks)
    }

    /// Stellt für jedes Standardziel ohne passendes Server-Attribut `SetSpecialUse` in die
    /// Warteschlange – nur mit Zustimmung (Opt-in) und wenn der Server es kann.
    pub(super) fn mark_targets(&self, index: usize) -> Task<Message> {
        let Some(account) = self.settings.accounts.get(index) else {
            return Task::none();
        };
        let supported = self
            .features
            .get(&account.id)
            .is_some_and(|f| f.mark_special_use);
        if !account.folders.mark_on_server || !supported {
            return Task::none();
        }
        let (Some(roles), Some(list), Some(store)) = (
            self.roles.get(&account.id),
            self.folders.get(&account.id),
            self.store.clone(),
        ) else {
            return Task::none();
        };
        let actions: Vec<Action> = roles
            .roles
            .iter()
            .filter_map(|e| {
                let target = e.target?;
                let folder = list.iter().find(|f| f.id == target)?;
                let attribute = e.resolved.role.attribute();
                let marked = folder
                    .info
                    .special_use
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case(attribute));
                (!marked).then(|| Action::SetSpecialUse {
                    folder: folder.info.name.clone(),
                    attribute: attribute.to_owned(),
                })
            })
            .collect();
        if actions.is_empty() {
            return Task::none();
        }
        let account = account.id.clone();
        Task::perform(
            engines::blocking(move || {
                for action in &actions {
                    store
                        .enqueue(&account, action, unix_now())
                        .map_err(|e| e.to_string())?;
                }
                Ok(())
            }),
            move |r| Message::Roles(RoleMsg::Queued(index, r)),
        )
    }

    /// Ordner einer Rolle der Konten, die zur gemeinsamen Ansicht gehören.
    pub(super) fn shared_folders(&self, role: Role) -> Vec<FolderId> {
        self.settings
            .accounts
            .iter()
            .filter(|a| a.in_shared)
            .filter_map(|a| self.roles.get(&a.id))
            .flat_map(|r| r.sources(role))
            .collect()
    }

    /// Ordner einer Rolle über alle Konten bzw. eines Kontos.
    pub(super) fn role_folders(&self, account: Option<usize>, role: Role) -> Vec<FolderId> {
        self.settings
            .accounts
            .iter()
            .enumerate()
            .filter(|(i, _)| account.is_none_or(|a| a == *i))
            .filter_map(|(_, a)| self.roles.get(&a.id))
            .flat_map(|r| r.sources(role))
            .collect()
    }

    /// Rolle eines Ordners nach der Zuordnung seines Kontos.
    pub fn folder_role(&self, folder: FolderId) -> Role {
        self.folder_by_id(folder)
            .map_or(Role::Other, |(account, f)| match self.roles.get(account) {
                Some(r) => r.role_of(f),
                None => folders::role(f),
            })
    }

    /// Zeigt die Liste das Etikett des Quellordners? Ja, wenn die Ansicht mehrere Ordner eines
    /// Kontos zusammenfasst (Rolle mit mehreren Quellen).
    pub fn list_labels(&self) -> bool {
        let mut seen = std::collections::HashSet::new();
        self.list
            .folders
            .iter()
            .filter_map(|f| self.folder_account.get(f))
            .any(|a| !seen.insert(*a))
    }
}
