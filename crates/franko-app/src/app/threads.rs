//! Konversationen in Liste und Vorschau (M06): auf-/zuklappen, Verlauf in der Vorschau,
//! Gelesen-Status für eine ganze Konversation, Umschalten je Ansicht.

use std::sync::Arc;
use std::time::Duration;

use franko_imap::sync::EngineCommand;
use franko_store::{FolderId, MessageSummary};
use iced::Task;

use super::{Franko, Message};
use crate::folders::Role;
use crate::reader::{self, Conversation, Fetched, MailState, Source, ThreadEntry, is_thread};
use crate::sync as engines;

#[derive(Debug, Clone)]
pub enum ThreadMsg {
    /// Konversation auf- bzw. zuklappen.
    Toggle(i64),
    /// Mail im Verlauf geladen (Konversation, Mail, Ergebnis).
    Loaded(i64, i64, Box<Result<Fetched, String>>),
    /// Mail im Verlauf auf- bzw. zuklappen.
    ToggleMail(i64),
    /// Verzögerung „als gelesen markieren“ für eine Mail im Verlauf abgelaufen.
    ReadDue(i64, i64),
    /// Zeilen für „Gelesen“ auf einer Konversation (Zeilen, neuer Zustand).
    Seen(Vec<MessageSummary>, bool),
    /// Linkziel unter dem Zeiger im Verlauf.
    Hover(Option<String>),
    /// Kontextmenü einer Ansicht in der Ordnerleiste öffnen/schließen.
    Menu(Option<Source>),
    /// „Als Konversationen anzeigen“ für eine Ansicht umschalten.
    ToggleSource(Source),
    /// Einstellungen → Lesen: Vorgabe für alle Ordner.
    Default(bool),
    /// Einstellungen → Lesen: eigene Antworten zeigen.
    OwnReplies(bool),
}

impl Franko {
    pub(super) fn thread_update(&mut self, msg: ThreadMsg) -> Task<Message> {
        match msg {
            ThreadMsg::Toggle(key) => self.toggle_thread(key, None),
            ThreadMsg::Loaded(key, id, result) => self.conversation_loaded(key, id, *result),
            ThreadMsg::ToggleMail(id) => {
                if let Some(c) = self.conversation.as_mut()
                    && !c.open.remove(&id)
                {
                    c.open.insert(id);
                }
                Task::none()
            }
            ThreadMsg::ReadDue(key, id) => {
                if self
                    .conversation
                    .as_ref()
                    .is_some_and(|c| c.key() == key && c.open.contains(&id))
                {
                    self.set_seen(id, true)
                } else {
                    Task::none()
                }
            }
            ThreadMsg::Seen(rows, seen) => {
                let ids: Vec<i64> = rows.iter().map(|r| r.id).collect();
                for row in rows {
                    self.list.rows.entry(row.id).or_insert(row);
                }
                Task::batch(ids.into_iter().map(|id| self.set_seen(id, seen)))
            }
            ThreadMsg::Hover(target) => {
                if let Some(c) = self.conversation.as_mut() {
                    c.hover = target;
                }
                Task::none()
            }
            ThreadMsg::Menu(source) => {
                self.folder_menu = source;
                Task::none()
            }
            ThreadMsg::ToggleSource(source) => {
                self.folder_menu = None;
                if let Some(key) = self.source_key(source) {
                    let set = &mut self.settings.reading.thread_exceptions;
                    if !set.remove(&key) {
                        set.insert(key);
                    }
                    self.save_settings();
                }
                if source == self.list.source {
                    self.reload_list(true)
                } else {
                    Task::none()
                }
            }
            ThreadMsg::Default(on) => {
                self.settings.reading.threads = on;
                self.save_settings();
                self.reload_list(true)
            }
            ThreadMsg::OwnReplies(on) => {
                self.settings.reading.own_replies = on;
                self.save_settings();
                self.reload_list(true)
            }
        }
    }

    /// Kennung einer Ansicht für die Einstellungen (bleibt über Cache-Neuaufbau gleich).
    pub(super) fn source_key(&self, source: Source) -> Option<String> {
        match source {
            Source::Shared(role) => Some(format!("gemeinsam:{role:?}").to_lowercase()),
            Source::Role(i, role) => self
                .settings
                .accounts
                .get(i)
                .map(|a| format!("{}:rolle:{role:?}", a.id.as_str()).to_lowercase()),
            Source::Folder(id) => self
                .folder_by_id(id)
                .map(|(a, f)| format!("{}:{}", a.as_str(), f.info.name)),
        }
    }

    /// Zeigt diese Ansicht Konversationen?
    pub fn threads_on(&self, source: Source) -> bool {
        let default = self.settings.reading.threads;
        match self.source_key(source) {
            Some(key) => default != self.settings.reading.thread_exceptions.contains(&key),
            None => default,
        }
    }

    /// Gesendet-Ordner, deren Mails als eigene Antworten in die Konversationen dieser Ansicht
    /// kommen.
    pub(super) fn own_reply_folders(&self, source: Source) -> Vec<FolderId> {
        if !self.settings.reading.own_replies {
            return Vec::new();
        }
        match source {
            Source::Shared(Role::Sent | Role::Drafts)
            | Source::Role(_, Role::Sent | Role::Drafts) => Vec::new(),
            Source::Shared(_) => self.role_folders(None, Role::Sent),
            Source::Role(i, _) => self.role_folders(Some(i), Role::Sent),
            Source::Folder(id) => {
                if matches!(self.folder_role(id), Role::Sent | Role::Drafts) {
                    return Vec::new();
                }
                match self.folder_account.get(&id) {
                    Some(i) => self.role_folders(Some(*i), Role::Sent),
                    None => Vec::new(),
                }
            }
        }
    }

    /// Klappt eine Konversation auf oder zu (`Some(true)`: auf, `Some(false)`: zu).
    pub(super) fn toggle_thread(&mut self, key: i64, open: Option<bool>) -> Task<Message> {
        if !self.list.threads.entries.contains_key(&key) {
            return Task::none();
        }
        let is_open = self.list.expanded.contains(&key);
        let want = open.unwrap_or(!is_open);
        if want == is_open {
            return Task::none();
        }
        if want {
            self.list.expanded.insert(key);
        } else {
            self.list.expanded.remove(&key);
            // Ausgewählte Mail darin: Auswahl geht auf die Konversation.
            if let Some(selected) = self.list.selected
                && self.list.threads.of.get(&selected) == Some(&key)
            {
                self.list.selected = Some(key);
            }
        }
        let (row, member) = (self.row_height(), self.member_height());
        self.list.flatten(row, member);
        self.request_rows()
    }

    /// Zeigt den Verlauf einer Konversation in der Vorschau.
    pub(super) fn select_thread(&mut self, key: i64) -> Task<Message> {
        self.list.select_single(key);
        self.preview = None;
        if self.conversation.as_ref().is_some_and(|c| c.key() == key) {
            return Task::none();
        }
        let Some(entry) = self.list.threads.entries.get(&key).cloned() else {
            self.conversation = None;
            return Task::none();
        };
        let ids = entry.members.clone();
        self.conversation = Some(Conversation::new(entry));
        Task::batch(
            ids.into_iter()
                .map(|id| self.load_conversation_mail(key, id)),
        )
    }

    fn load_conversation_mail(&self, key: i64, id: i64) -> Task<Message> {
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        let opener = self.opener();
        Task::perform(
            engines::blocking(move || reader::fetch(&store, id, &[], opener.as_ref())),
            move |r| Message::Thread(ThreadMsg::Loaded(key, id, Box::new(r))),
        )
    }

    fn conversation_loaded(
        &mut self,
        key: i64,
        id: i64,
        result: Result<Fetched, String>,
    ) -> Task<Message> {
        // „Nur Liste“: Der Verlauf ist nicht zu sehen, also auch nicht gelesen.
        let delay =
            if self.settings.appearance.reading_pane == franko_core::layout::ReadingPane::Off {
                None
            } else {
                self.settings.reading.mark_read.delay_secs()
            };
        let engine = {
            let Some(c) = self.conversation.as_mut() else {
                return Task::none();
            };
            if c.key() != key {
                return Task::none();
            }
            let own = c.entry.own.contains(&id);
            let Some(mail) = c.mails.get_mut(&id) else {
                return Task::none();
            };
            match result {
                Err(e) => {
                    mail.state = MailState::Failed(e);
                    return Task::none();
                }
                Ok(fetched) => {
                    if fetched.summary.is_some() {
                        mail.summary = fetched.summary;
                    }
                    let unread = mail.summary.as_ref().is_some_and(|s| !s.seen) && !own;
                    if unread {
                        c.open.insert(id);
                    }
                    match fetched.mail {
                        Some(loaded) => {
                            mail.state = MailState::Ready(loaded);
                            if !unread {
                                return Task::none();
                            }
                            return match delay {
                                None => Task::none(),
                                Some(0) => self.set_seen(id, true),
                                Some(secs) => Task::perform(
                                    async move {
                                        tokio::time::sleep(Duration::from_secs(u64::from(secs)))
                                            .await;
                                    },
                                    move |()| Message::Thread(ThreadMsg::ReadDue(key, id)),
                                ),
                            };
                        }
                        None => match mail.summary.as_ref().map(|s| (s.folder, s.uid)) {
                            Some(at) => {
                                mail.state = MailState::Fetching;
                                Some(at)
                            }
                            None => {
                                mail.state = MailState::Missing;
                                None
                            }
                        },
                    }
                }
            }
        };
        if let Some((folder, uid)) = engine
            && let Some(engine) = self
                .folder_by_id(folder)
                .and_then(|(a, _)| self.engines.get(a))
        {
            engine.send(EngineCommand::FetchBody(folder, uid));
        }
        Task::none()
    }

    /// Inhalt vom Server angekommen: Mails im Verlauf neu laden.
    pub(super) fn conversation_body_arrived(
        &mut self,
        folder: FolderId,
        uid: u32,
        found: bool,
    ) -> Task<Message> {
        let Some(c) = self.conversation.as_mut() else {
            return Task::none();
        };
        let key = c.key();
        let mut reload = Vec::new();
        for (id, mail) in &mut c.mails {
            let here = mail
                .summary
                .as_ref()
                .is_some_and(|s| s.folder == folder && s.uid == uid);
            if !here || !matches!(mail.state, MailState::Fetching) {
                continue;
            }
            if found {
                mail.state = MailState::Loading;
                reload.push(*id);
            } else {
                mail.state = MailState::Missing;
            }
        }
        Task::batch(
            reload
                .into_iter()
                .map(|id| self.load_conversation_mail(key, id)),
        )
    }

    /// „Gelesen“ auf einer Konversation: alle Mails der Ansicht (nicht die eigenen Antworten)
    /// werden gelesen – oder, wenn schon alle gelesen sind, ungelesen.
    pub(super) fn toggle_thread_seen(&mut self, key: i64) -> Task<Message> {
        let Some(entry) = self.list.threads.entries.get(&key) else {
            return Task::none();
        };
        let seen = entry.unread > 0;
        let targets: Vec<i64> = entry.targets().collect();
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        Task::perform(
            engines::blocking(move || store.summaries(&targets).map_err(|e| e.to_string())),
            move |rows| match rows {
                Ok(rows) => Message::Thread(ThreadMsg::Seen(rows, seen)),
                Err(e) => {
                    tracing::error!(error = %e, "Zeilen nicht gelesen");
                    Message::Noop
                }
            },
        )
    }

    /// Gelesen-Status einer Mail hat sich geändert: Zähler der Konversation nachführen.
    pub(super) fn thread_seen_changed(&mut self, id: i64, seen: bool) {
        let Some(key) = self.list.threads.of.get(&id).copied() else {
            return;
        };
        let update = |e: &mut ThreadEntry| {
            if e.own.contains(&id) {
                return;
            }
            if seen {
                e.unread = e.unread.saturating_sub(1);
            } else {
                e.unread += 1;
            }
        };
        if let Some(e) = Arc::make_mut(&mut self.list.threads).entries.get_mut(&key) {
            update(e);
        }
        if let Some(c) = self.conversation.as_mut()
            && c.key() == key
        {
            update(&mut c.entry);
            if let Some(s) = c.mails.get_mut(&id).and_then(|m| m.summary.as_mut()) {
                s.seen = seen;
            }
        }
    }

    /// Zeile einer Mail im Verlauf.
    pub(super) fn conversation_summary(&self, id: i64) -> Option<MessageSummary> {
        self.conversation
            .as_ref()
            .and_then(|c| c.mails.get(&id))
            .and_then(|m| m.summary.clone())
    }

    /// Mail, die für eine Listenzeile steht (Konversation: ihre neueste Mail der Ansicht).
    pub(super) fn mail_for_row(&self, key: i64) -> Option<i64> {
        if is_thread(key) {
            self.list
                .threads
                .entries
                .get(&key)
                .and_then(ThreadEntry::newest)
        } else {
            Some(key)
        }
    }
}
