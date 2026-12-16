//! Suche (M09): Suchfeld in der Aktionsleiste, Bereich, Filter-Chips, Treffer statt der Liste,
//! Server-Suche für nicht geladene Inhalte und die Indexierung im Hintergrund.
//!
//! Die Suche beginnt mit dem ersten Zeichen im Feld: Die Liste merkt sich ihre Ansicht (Ordner,
//! Filter, Auswahl, Scrollstand) und zeigt die Treffer flach. Esc stellt die Ansicht wieder her.

use std::fmt;
use std::time::Duration;

use franko_core::i18n::tr;
use franko_imap::sync::EngineCommand;
use franko_store::FolderId;
use franko_store::search::Query;
use iced::Task;
use iced::widget::operation::{self, AbsoluteOffset};

use super::{Franko, Message};
use crate::reader::{ListSnapshot, Source};
use crate::sync as engines;
use crate::ui::main_window;

/// Wartezeit nach der letzten Eingabe, bevor der Server gefragt wird.
const SERVER_DELAY: Duration = Duration::from_millis(600);
/// So lange darf die Server-Suche insgesamt dauern.
const SERVER_TIMEOUT: Duration = Duration::from_secs(20);
/// Höchstens so viele Ordner je Server-Suche.
const SERVER_FOLDERS: usize = 50;
/// Mails je Schritt der Indexierung.
const INDEX_BATCH: usize = 500;

/// Wo gesucht wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    /// Die Ansicht, aus der die Suche kam (Ordner oder Rolle).
    #[default]
    Folder,
    /// Alle Ordner des Kontos dieser Ansicht.
    Account,
    /// Alle Ordner aller Konten.
    All,
}

pub const SCOPES: [Scope; 3] = [Scope::Folder, Scope::Account, Scope::All];

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(tr(match self {
            Scope::Folder => "Dieser Ordner",
            Scope::Account => "Dieses Konto",
            Scope::All => "Alle Konten",
        }))
    }
}

/// Zeitraum-Chip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Period {
    #[default]
    Any,
    Week,
    Month,
    Year,
}

pub const PERIODS: [Period; 4] = [Period::Any, Period::Week, Period::Month, Period::Year];

impl Period {
    /// Frühestes Eingangsdatum (Unix-Sekunden) relativ zu `now`.
    pub fn since(self, now: i64) -> Option<i64> {
        let days = match self {
            Period::Any => return None,
            Period::Week => 7,
            Period::Month => 30,
            Period::Year => 365,
        };
        Some(now - days * 86_400)
    }
}

impl fmt::Display for Period {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(tr(match self {
            Period::Any => "Jederzeit",
            Period::Week => "Letzte 7 Tage",
            Period::Month => "Letzte 30 Tage",
            Period::Year => "Letztes Jahr",
        }))
    }
}

/// Konto-Chip: alle Konten oder eines (Index in den Einstellungen).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountChoice {
    pub index: Option<usize>,
    pub name: String,
}

impl fmt::Display for AccountChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

/// Beschriftung „alle Konten“ im Konto-Chip.
pub const ALL_ACCOUNTS: &str = "Alle Konten";

/// Zustand der Suche.
#[derive(Debug, Default)]
pub struct SearchState {
    /// Inhalt des Suchfelds.
    pub text: String,
    /// Daraus gelesene Anfrage.
    pub query: Query,
    /// Wörter zum Hervorheben.
    pub needles: Vec<String>,
    pub scope: Scope,
    pub period: Period,
    pub account: Option<usize>,
    /// Ansicht vor der Suche; `Some` heißt: Die Liste zeigt Treffer.
    pub saved: Option<ListSnapshot>,
    /// Treffer der Server-Suche (Mail-IDs) für die aktuelle Eingabe.
    pub server: Vec<i64>,
    /// Die Server-Suche läuft.
    pub server_running: bool,
    /// Zählt Eingaben hoch; ältere Server-Antworten werden verworfen.
    serial: u64,
}

impl SearchState {
    /// Zeigt die Liste Treffer?
    pub fn active(&self) -> bool {
        self.saved.is_some()
    }
}

#[derive(Debug, Clone)]
pub enum SearchMsg {
    /// Strg/Cmd+F: ins Suchfeld.
    Focus,
    Input(String),
    /// Enter im Suchfeld: Server sofort fragen.
    Submit,
    Scope(Scope),
    Period(Period),
    Account(Option<usize>),
    /// Esc oder ×: Suche beenden, vorige Ansicht zurück.
    Clear,
    /// Wartezeit nach der Eingabe abgelaufen.
    ServerDue(u64),
    /// Ordner, in denen Inhalte fehlen (dort fragt Franko den Server).
    ServerFolders(u64, Result<Vec<FolderId>, String>),
    ServerHits(u64, Result<Vec<i64>, String>),
    /// Indexierung fertig: so viele Mails neu im Index.
    Indexed(Result<usize, String>),
}

impl Franko {
    pub(super) fn search_update(&mut self, msg: SearchMsg) -> Task<Message> {
        match msg {
            SearchMsg::Focus => Task::batch([
                operation::focus(main_window::ids::SEARCH),
                operation::select_all(main_window::ids::SEARCH),
            ]),
            SearchMsg::Input(text) => {
                self.search.text = text;
                if !self.search.active() && self.search.text.trim().is_empty() {
                    return Task::none();
                }
                if !self.search.active() {
                    self.begin_search();
                }
                self.search_changed()
            }
            SearchMsg::Submit => {
                if !self.search.active() {
                    return Task::none();
                }
                self.search.serial += 1;
                self.server_search(self.search.serial)
            }
            SearchMsg::Scope(scope) => {
                self.search.scope = scope;
                self.refilter()
            }
            SearchMsg::Period(period) => {
                self.search.period = period;
                self.refilter()
            }
            SearchMsg::Account(account) => {
                self.search.account = account;
                self.refilter()
            }
            SearchMsg::Clear => self.end_search(true),
            SearchMsg::ServerDue(serial) if serial == self.search.serial => {
                self.server_search(serial)
            }
            SearchMsg::ServerDue(_) => Task::none(),
            SearchMsg::ServerFolders(serial, result) if serial == self.search.serial => {
                self.server_folders(serial, result)
            }
            SearchMsg::ServerFolders(..) => Task::none(),
            SearchMsg::ServerHits(serial, result) if serial == self.search.serial => {
                self.search.server_running = false;
                match result {
                    Ok(ids) if self.search.active() => {
                        self.search.server = ids;
                        self.reload_list(true)
                    }
                    Ok(_) => Task::none(),
                    Err(e) => {
                        tracing::warn!(error = %e, "Treffer der Server-Suche nicht zugeordnet");
                        Task::none()
                    }
                }
            }
            SearchMsg::ServerHits(..) => Task::none(),
            SearchMsg::Indexed(result) => {
                self.indexing = false;
                let mut tasks = Vec::new();
                match result {
                    Ok(n) if n > 0 && self.search.active() => tasks.push(self.reload_list(false)),
                    Ok(_) => {}
                    Err(e) => tracing::error!(error = %e, "Suchindex nicht aktualisiert"),
                }
                if std::mem::take(&mut self.index_again) {
                    tasks.push(self.start_indexing());
                }
                Task::batch(tasks)
            }
        }
    }

    /// Merkt sich die Ansicht und schaltet die Liste auf Treffer.
    fn begin_search(&mut self) {
        self.search.saved = Some(self.list.snapshot());
        self.list.selected = None;
        self.list.marked.clear();
        self.list.anchor = None;
        self.list.expanded.clear();
        self.row_menu = None;
        self.folder_menu = None;
        self.focus = crate::app::Area::List;
    }

    /// Eingabe geändert: lokal sofort, den Server nach einer kurzen Pause.
    fn search_changed(&mut self) -> Task<Message> {
        let query = Query::parse(&self.search.text);
        self.search.needles = query.needles();
        self.search.query = query;
        self.search.serial += 1;
        self.search.server.clear();
        self.search.server_running = false;
        let serial = self.search.serial;
        let mut tasks = vec![self.requery()];
        if self.search.query.has_text() {
            tasks.push(Task::perform(
                async { tokio::time::sleep(SERVER_DELAY).await },
                move |()| Message::Search(SearchMsg::ServerDue(serial)),
            ));
        }
        Task::batch(tasks)
    }

    /// Bereich oder Chip geändert: Treffer neu, Server-Treffer neu erfragen.
    fn refilter(&mut self) -> Task<Message> {
        if !self.search.active() {
            return Task::none();
        }
        self.search_changed()
    }

    /// Beendet die Suche; `restore`: vorige Ansicht samt Auswahl und Scrollstand zurück.
    pub(super) fn end_search(&mut self, restore: bool) -> Task<Message> {
        self.search.text.clear();
        self.search.query = Query::default();
        self.search.needles.clear();
        self.search.server.clear();
        self.search.server_running = false;
        self.search.serial += 1;
        let Some(saved) = self.search.saved.take() else {
            return Task::none();
        };
        if !restore {
            return Task::none();
        }
        let selected = saved.selected;
        let offset = saved.offset;
        self.list.restore(saved);
        self.focus = crate::app::Area::List;
        let mut tasks = vec![
            operation::scroll_to(
                main_window::ids::LIST_SCROLL,
                AbsoluteOffset {
                    x: None,
                    y: Some(offset),
                },
            ),
            self.reload_list(true),
        ];
        // Vorschau wie vorher: Die Auswahl war vielleicht ein Treffer.
        match selected {
            Some(key) if self.preview_key() != Some(key) => {
                let marked = std::mem::take(&mut self.list.marked);
                let anchor = self.list.anchor;
                tasks.push(self.select_message(key));
                self.list.marked = marked;
                self.list.anchor = anchor;
            }
            Some(_) => {}
            None => {
                self.preview = None;
                self.conversation = None;
            }
        }
        Task::batch(tasks)
    }

    /// Mail oder Konversation in der Vorschau.
    fn preview_key(&self) -> Option<i64> {
        self.conversation
            .as_ref()
            .map(|c| c.key())
            .or_else(|| self.preview.as_ref().map(|r| r.id))
    }

    /// Ansicht, aus der die Suche kam.
    fn search_origin(&self) -> Source {
        self.search
            .saved
            .as_ref()
            .map_or(self.list.source, |s| s.source)
    }

    /// Konto der Ansicht; in gemeinsamen Ansichten das Konto der gewählten Mail, sonst das erste.
    fn search_account(&self) -> Option<usize> {
        match self.search_origin() {
            Source::Folder(id) => self.folder_account.get(&id).copied(),
            Source::Role(index, _) => Some(index),
            Source::Shared(_) => self
                .search
                .saved
                .as_ref()
                .and_then(|s| s.selected)
                .and_then(|id| self.find_summary(id))
                .and_then(|m| self.folder_account.get(&m.folder).copied())
                .or((!self.settings.accounts.is_empty()).then_some(0)),
        }
    }

    /// Wählbare Ordner eines Kontos (Index).
    fn account_folders(&self, index: usize) -> Vec<FolderId> {
        self.settings
            .accounts
            .get(index)
            .and_then(|a| self.folders.get(&a.id))
            .map(|list| {
                list.iter()
                    .filter(|f| f.info.selectable)
                    .map(|f| f.id)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Ordner, in denen gesucht wird: Bereich, eingeschränkt durch den Konto-Chip.
    pub(super) fn search_folders(&self) -> Vec<FolderId> {
        let mut folders = match self.search.scope {
            Scope::Folder => self.source_folders(self.search_origin()),
            Scope::Account => self
                .search_account()
                .map(|i| self.account_folders(i))
                .unwrap_or_default(),
            Scope::All => (0..self.settings.accounts.len())
                .flat_map(|i| self.account_folders(i))
                .collect(),
        };
        if let Some(index) = self.search.account {
            folders.retain(|f| self.folder_account.get(f) == Some(&index));
        }
        folders
    }

    /// Server-Suche: zuerst die Ordner finden, in denen Inhalte fehlen.
    fn server_search(&mut self, serial: u64) -> Task<Message> {
        if !self.search.active() || !self.search.query.has_text() {
            return Task::none();
        }
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        let folders = self.search_folders();
        self.search.server_running = true;
        Task::perform(
            engines::blocking(move || {
                store
                    .folders_missing_bodies(&folders)
                    .map_err(|e| e.to_string())
            }),
            move |r| Message::Search(SearchMsg::ServerFolders(serial, r)),
        )
    }

    /// Fragt die Engines der Konten (nur verbundene); die UIDs werden Mail-IDs.
    fn server_folders(
        &mut self,
        serial: u64,
        result: Result<Vec<FolderId>, String>,
    ) -> Task<Message> {
        let folders = result.unwrap_or_else(|e| {
            tracing::error!(error = %e, "Ordner für die Server-Suche nicht gelesen");
            Vec::new()
        });
        let criteria = self.search.query.imap();
        let mut waiting = Vec::new();
        for folder in folders.into_iter().take(SERVER_FOLDERS) {
            let Some((account, f)) = self.folder_by_id(folder) else {
                continue;
            };
            if !matches!(
                self.sync_status.get(account),
                Some(crate::sync::SyncStatus::Online(_))
            ) {
                continue;
            }
            let Some(engine) = self.engines.get(account) else {
                continue;
            };
            let (reply, rx) = tokio::sync::oneshot::channel();
            engine.send(EngineCommand::Search {
                folder: f.info.name.clone(),
                criteria: criteria.clone(),
                reply,
            });
            waiting.push((folder, rx));
        }
        let Some(store) = self.store.clone().filter(|_| !waiting.is_empty()) else {
            self.search.server_running = false;
            return Task::none();
        };
        Task::perform(
            async move {
                let deadline = tokio::time::Instant::now() + SERVER_TIMEOUT;
                let mut found = Vec::new();
                for (folder, rx) in waiting {
                    match tokio::time::timeout_at(deadline, rx).await {
                        Ok(Ok(Ok(uids))) => found.push((folder, uids)),
                        // Ohne Text: Server-Meldungen können den Suchbegriff wiederholen.
                        Ok(Ok(Err(_))) => tracing::warn!("Server-Suche abgelehnt oder offline"),
                        Ok(Err(_)) | Err(_) => tracing::warn!("Server-Suche ohne Antwort"),
                    }
                }
                engines::blocking(move || {
                    let mut ids = Vec::new();
                    for (folder, uids) in found {
                        ids.extend(
                            store
                                .ids_for_uids(folder, &uids)
                                .map_err(|e| e.to_string())?,
                        );
                    }
                    Ok(ids)
                })
                .await
            },
            move |r| Message::Search(SearchMsg::ServerHits(serial, r)),
        )
    }

    /// Indexiert neue Inhalte im Hintergrund – immer nur ein Lauf; was währenddessen dazukommt,
    /// holt ein zweiter Lauf nach.
    pub(super) fn start_indexing(&mut self) -> Task<Message> {
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        if self.indexing {
            self.index_again = true;
            return Task::none();
        }
        self.indexing = true;
        Task::perform(
            engines::blocking(move || {
                let mut total = 0;
                loop {
                    let n = store
                        .index_pending(INDEX_BATCH)
                        .map_err(|e| e.to_string())?;
                    if n == 0 {
                        return Ok(total);
                    }
                    total += n;
                }
            }),
            |r| Message::Search(SearchMsg::Indexed(r)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_reach_back_from_now() {
        let now = 1_000_000_000;
        assert_eq!(Period::Any.since(now), None);
        assert_eq!(Period::Week.since(now), Some(now - 7 * 86_400));
        assert_eq!(Period::Year.since(now), Some(now - 365 * 86_400));
        assert_eq!(Scope::default(), Scope::Folder);
    }
}
