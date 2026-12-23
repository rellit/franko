//! Verfassen-Fenster (M10): Öffnen (neu, Antworten, Weiterleiten, Entwurf), Eingaben, Adress-
//! Chips mit Vorschlägen, Formatleiste, Anhänge, laufendes Sichern, Prüfen und Senden.
//!
//! Die reine Logik steht in [`crate::compose`], der Versand im Postausgang ([`super::outbox`]).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use franko_core::account::{EditorMode, Protocol};
use franko_core::action::Action;
use franko_core::i18n::{tr, trf};
use franko_core::mailto::Mailto;
use franko_core::richtext::{self, Document};
use franko_core::signature;
use franko_mime::compose::{self as mime, Purpose};
use franko_store::{DraftFile, KnownAddress, NewOutgoing, Store};
use iced::keyboard::{Key, Modifiers, key::Named};
use iced::widget::image::Handle;
use iced::widget::{operation, text_editor};
use iced::{Size, Task, window};

use super::compose_rich::{self, LinkEdit, RichMenu, RichMsg};
use super::{Franko, Message, WindowKind, unix_now};
use crate::compose::{self, Draft, Field, FileRef, Format, Kind, Origin, Warning};
use crate::folders::Role;
use crate::reader::Loaded;
use crate::sync as engines;

/// Reihenfolge der lokalen Entwurfs-Schreibvorgänge. Sie laufen parallel im Threadpool; ein
/// früher geplanter Stand (etwa das erste Sichern beim Öffnen) darf einen später geplanten
/// (Senden, Verwerfen) nie überschreiben.
#[derive(Clone, Default)]
pub struct DraftWrites {
    next: Arc<std::sync::atomic::AtomicU64>,
    done: Arc<std::sync::Mutex<std::collections::HashMap<String, u64>>>,
}

impl DraftWrites {
    /// Platz in der Reihenfolge; auf dem UI-Thread ziehen, wenn der Schreibvorgang geplant wird.
    pub fn ticket(&self) -> u64 {
        self.next.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
    }

    /// Führt `write` für den Entwurf `id` aus, außer ein später geplanter Vorgang war schon da.
    pub fn run<T>(
        &self,
        id: &str,
        ticket: u64,
        write: impl FnOnce() -> Result<T, String>,
    ) -> Result<Option<T>, String> {
        let mut done = self
            .done
            .lock()
            .map_err(|_| "Entwurfssperre vergiftet".to_owned())?;
        if done.get(id).is_some_and(|&t| t > ticket) {
            return Ok(None);
        }
        let result = write()?;
        done.insert(id.to_owned(), ticket);
        Ok(Some(result))
    }
}

/// Nach so langer Tipp-Pause wird lokal gesichert.
pub const SAVE_DELAY: Duration = Duration::from_millis(800);
/// So oft (bei Änderungen) geht der Entwurf auf den Server.
pub const SERVER_EVERY: Duration = Duration::from_secs(300);
/// Höchstens so viele Vorschläge.
pub const SUGGESTIONS: usize = 6;

/// IDs der Eingaben (Fokus, Tests).
pub mod ids {
    pub const TO: &str = "verfassen-an";
    pub const CC: &str = "verfassen-cc";
    pub const BCC: &str = "verfassen-bcc";
    pub const SUBJECT: &str = "verfassen-betreff";
    pub const PASSPHRASE: &str = "verfassen-passphrase";
    pub const EDITOR: &str = "verfassen-text";
    /// Adresse in der Linkleiste (Modus *Formatiert*).
    pub const LINK: &str = "verfassen-link";
    /// Knopf „Bild einfügen“ (für Tests).
    pub const IMAGE: &str = "verfassen-bild";

    pub fn field(f: crate::compose::Field) -> &'static str {
        match f {
            crate::compose::Field::To => TO,
            crate::compose::Field::Cc => CC,
            crate::compose::Field::Bcc => BCC,
        }
    }
}

/// Auswahl beim Schließen eines Fensters mit Inhalt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseChoice {
    /// Entwurf auf den Server (Rolle Entwürfe) und schließen.
    Keep,
    /// Entwurf löschen und schließen.
    Discard,
    /// Weiter schreiben.
    Cancel,
}

/// Nachrichten eines Verfassen-Fensters.
#[derive(Debug, Clone)]
pub enum ComposeMsg {
    /// Absender: Index in [`compose::identities`].
    From(usize),
    /// Signatur von Hand gewählt (Kennung, `None` = keine).
    Signature(Option<String>),
    Input(Field, String),
    /// Enter im Feld: Vorschlag oder Eingabe wird Chip.
    Submit(Field),
    RemoveChip(Field, usize),
    Pick(Field, usize),
    ToggleCc,
    Subject(String),
    SubjectSubmit,
    Edit(text_editor::Action),
    /// Modus *Formatiert* (M16).
    Rich(RichMsg),
    Mode(EditorMode),
    Format(Format),
    /// Weitergeleitete Mail als Anhang (statt im Text) und zurück.
    ForwardAttached(bool),
    Attach,
    /// Gezogene Dateien: im Modus *Formatiert* kommen Bilder in den Text.
    Files(Vec<PathBuf>),
    /// Über **Anhängen** gewählte Dateien: immer Anhänge.
    Attachments(Vec<PathBuf>),
    FilesRead(Result<Vec<DraftFile>, String>),
    RemoveFile(i64),
    Send,
    /// Hinweise gesehen, trotzdem senden.
    SendAnyway,
    Queued(Result<i64, String>),
    SaveDue(u64),
    Saved(Result<(), String>),
    ServerDue(u64),
    ServerSaved(Result<(), String>),
    CloseRequested,
    Close(CloseChoice),
    /// Taste, die kein Widget verbraucht hat (Tab, Pfeile) oder Rücktaste in einem Feld.
    Key(Key, Modifiers),
    Backspace(Field, bool),
    Limit(Option<u64>),
    /// Schalter „Signieren“ (M12).
    ToggleSign,
    /// Schalter „Verschlüsseln“.
    ToggleEncrypt,
    /// Vorschlag „Verschlüsseln“ angenommen bzw. abgelehnt.
    SuggestEncrypt(bool),
    /// Fehlende Empfängerschlüssel: nur signieren.
    SignOnly,
    /// Fehlende Empfängerschlüssel im Web Key Directory suchen.
    /// **Schlüssel suchen** (alle gewählten Verzeichnisse).
    LookupKeys,
    /// Suche fertig; `auto`: von selbst gestartet.
    KeysLooked(crate::crypto::Lookup, bool),
    /// Angebotenen Schlüssel eines Empfängers übernehmen (Adresse, Fingerabdruck; ADR 0023).
    AcceptOffer(String, String),
    OfferAccepted(Result<(), String>),
    /// Passphrase für den gesperrten Signaturschlüssel.
    SignPassphrase(String),
    UnlockSigner,
    SignerUnlocked(Result<(), String>),
    /// Versand scheiterte: Signaturschlüssel gesperrt.
    Locked(franko_crypto::KeyRef),
}

/// Weitergeleitete Mail (für den Wechsel zwischen „im Text“ und „als Anhang“).
#[derive(Debug, Clone)]
pub struct Forwarded {
    pub mail: Arc<Loaded>,
    pub attached: bool,
    /// Dateien des Entwurfs, die von der Weiterleitung stammen.
    pub files: Vec<i64>,
}

/// Zustand eines Verfassen-Fensters.
#[derive(Debug)]
pub struct Composer {
    pub draft: Draft,
    /// Text im Modus *Nur Text*.
    pub editor: text_editor::Content,
    /// Text im Modus *Formatiert* (M16).
    pub rich: richtext::Editor,
    /// Inhalte der Bilder im formatierten Text und in Originalen (Dateinummer → Daten).
    pub inline: HashMap<i64, Arc<Vec<u8>>>,
    /// Vorschauen der Bilder (Dateinummer → Bild).
    pub images: HashMap<i64, Handle>,
    /// Originale in Antworten auf HTML-Mails, von Blitz gezeichnet.
    pub originals: HashMap<u64, crate::ui::rich_editor::OriginalView>,
    /// Breite des Editors für die Originale (vom Widget gemeldet).
    pub rich_width: Option<f32>,
    /// Linkleiste.
    pub link: Option<LinkEdit>,
    /// Kontextmenü im Modus *Formatiert*.
    pub rich_menu: Option<RichMenu>,
    /// Stand beim Wechsel zu *Nur Text*: Text und formatierter Text.
    pub(super) switched: Option<(String, Document)>,
    /// Was je Feld gerade getippt wird.
    pub inputs: [String; 3],
    pub suggestions: Vec<KnownAddress>,
    pub suggest_field: Option<Field>,
    pub highlighted: usize,
    /// Feld, dessen Eingabe die letzte Rücktaste leerte (dann löscht sie keinen Chip).
    emptied: Option<Field>,
    pub warnings: Vec<Warning>,
    pub problem: Option<String>,
    /// Hinweise gesehen: das nächste Senden geht trotzdem.
    pub confirmed: bool,
    /// Rückfrage beim Schließen.
    pub closing: bool,
    pub saved_at: Option<i64>,
    serial: u64,
    server_serial: u64,
    /// Seit der letzten Fassung auf dem Server geändert.
    server_dirty: bool,
    pub sending: bool,
    pub forwarded: Option<Forwarded>,
    /// Rechtschreibprüfung (M11).
    pub spell: super::spell::ComposerSpell,
    /// WKD-Suche läuft bzw. ihr Ergebnis (M12).
    pub lookup_busy: bool,
    pub lookup_note: Option<String>,
    /// Adressen, die dieses Fenster schon von selbst gesucht hat.
    pub auto_looked: std::collections::HashSet<String>,
    /// Gesperrter Signaturschlüssel und die getippte Passphrase.
    pub unlock: Option<(franko_crypto::KeyRef, zeroize::Zeroizing<String>)>,
    /// *Verschlüsseln* hat Franko von selbst eingeschaltet (ADR 0023); es geht wieder aus,
    /// wenn ein Empfänger ohne Schlüssel dazukommt.
    pub encrypt_auto: bool,
}

impl Composer {
    pub fn new(mut draft: Draft) -> Self {
        let editor = text_editor::Content::with_text(&draft.text);
        // Formatiert ohne formatierten Text: Entwurf aus 0.9 (Markdown) oder neu.
        let rich = if draft.mode == EditorMode::Formatted {
            let doc = draft
                .rich
                .get_or_insert_with(|| {
                    compose::rich_from_text(&draft.text, draft.signature_block.as_deref(), true)
                })
                .clone();
            draft.text = doc.to_plain();
            richtext::Editor::new(doc)
        } else {
            richtext::Editor::default()
        };
        Self {
            draft,
            editor,
            rich,
            inline: HashMap::new(),
            images: HashMap::new(),
            originals: HashMap::new(),
            rich_width: None,
            link: None,
            rich_menu: None,
            switched: None,
            inputs: Default::default(),
            suggestions: Vec::new(),
            suggest_field: None,
            highlighted: 0,
            emptied: None,
            warnings: Vec::new(),
            problem: None,
            confirmed: false,
            closing: false,
            saved_at: None,
            serial: 0,
            server_serial: 0,
            server_dirty: false,
            sending: false,
            forwarded: None,
            spell: super::spell::ComposerSpell::default(),
            lookup_busy: false,
            lookup_note: None,
            auto_looked: std::collections::HashSet::new(),
            unlock: None,
            encrypt_auto: false,
        }
    }

    /// Getipptes aller Felder wird zu Chips (vor dem Senden, bei Tab).
    pub fn commit_inputs(&mut self) {
        for f in Field::ALL {
            let text = std::mem::take(&mut self.inputs[f.index()]);
            let (mut chips, rest) = compose::split_input(&format!("{text},"));
            debug_assert!(rest.is_empty());
            self.draft.recipients[f.index()].append(&mut chips);
        }
        self.suggestions.clear();
        self.suggest_field = None;
    }
}

pub fn window_settings() -> window::Settings {
    window::Settings {
        size: Size::new(920.0, 860.0),
        min_size: Some(Size::new(600.0, 480.0)),
        // Schließen fragt nach (Entwurf behalten oder verwerfen).
        exit_on_close_request: false,
        ..window::Settings::default()
    }
}

impl Franko {
    // --------------------------------------------------------------------------------------------
    // Öffnen

    /// Konto für „Neu“: das des aktuellen Ordners, sonst das erste.
    pub(super) fn current_account(&self) -> Option<usize> {
        let folder = self.list.folders.first().copied();
        folder
            .and_then(|f| self.folder_account.get(&f).copied())
            .or_else(|| (!self.settings.accounts.is_empty()).then_some(0))
    }

    /// Öffnet ein Verfassen-Fenster für `draft` und sichert ihn sofort (mit `files`).
    pub(super) fn open_composer(
        &mut self,
        draft: Draft,
        files: Vec<DraftFile>,
        forwarded: Option<Forwarded>,
    ) -> Task<Message> {
        let (window, open) = self.open_window(window_settings(), WindowKind::Compose);
        let focus = if draft.recipients[0].is_empty() {
            ids::TO
        } else {
            ids::EDITOR
        };
        let mut composer = Composer::new(draft);
        composer.forwarded = forwarded;
        composer.server_dirty = true;
        let formatted = composer.draft.mode == EditorMode::Formatted;
        self.composers.insert(window, composer);
        // Erst die Vorgaben der Verschlüsselung, dann sichern: Schaltet „Verschlüsseln, wenn
        // möglich“ ein, liegt schon der erste Entwurf nur versiegelt ab.
        self.crypto_auto_encrypt(window);
        let save = self
            .composers
            .get(&window)
            .map_or_else(Task::none, |c| self.save_draft(c, files.clone()));
        let rich = self.rich_open(window, &files);
        // Sprache der Rechtschreibprüfung: von Hand gewählt (wieder geöffneter Entwurf) oder
        // Vorgabe der Identität.
        let lang = self
            .composers
            .get(&window)
            .and_then(|c| c.draft.spell_language.clone())
            .map(|l| (Some(l), true))
            .unwrap_or_else(|| (self.composer_language(window), false));
        if let Some(c) = self.composers.get_mut(&window) {
            (c.spell.lang, c.spell.lang_manual) = lang;
        }
        let mut tasks = vec![
            open,
            operation::focus(focus),
            save,
            rich,
            self.load_known(),
            self.schedule_server_save(window),
            self.spell_schedule(window),
        ];
        if focus == ids::EDITOR && !formatted {
            tasks.push(Task::done(Message::Compose(
                window,
                ComposeMsg::Edit(text_editor::Action::Move(
                    text_editor::Motion::DocumentStart,
                )),
            )));
        }
        Task::batch(tasks)
    }

    /// Strg+N: leeres Fenster.
    pub(super) fn new_mail(&mut self) -> Task<Message> {
        self.new_mail_with(&Mailto::default())
    }

    fn new_mail_with(&mut self, mail: &Mailto) -> Task<Message> {
        let account = self.current_account();
        let (id, mode) = match account.and_then(|i| self.settings.accounts.get(i)) {
            Some(a) => (
                Some(a.id.clone()),
                a.identities.first().map(|i| i.editor).unwrap_or_default(),
            ),
            None => (None, EditorMode::default()),
        };
        let mut draft = Draft::new(compose::unique(), id, 0, mode);
        draft.recipients = [mail.to.clone(), mail.cc.clone(), mail.bcc.clone()];
        draft.show_cc = !mail.cc.is_empty() || !mail.bcc.is_empty();
        draft.subject.clone_from(&mail.subject);
        if !mail.body.is_empty() {
            draft.text.clone_from(&mail.body);
            if mode == EditorMode::Formatted {
                draft.rich = Some(compose::rich_from_text(&mail.body, None, false));
            }
        }
        let files = self.sign(&mut draft, signature::Use::New);
        self.crypto_defaults(&mut draft, false);
        self.open_composer(draft, files, None)
    }

    /// Neue Mail mit den Angaben aus einem `mailto:`-Link. Ohne Konto geschieht nichts (dann ist
    /// der Assistent offen).
    pub(super) fn mail_to(&mut self, mail: &Mailto) -> Task<Message> {
        if self.settings.accounts.is_empty() {
            return Task::none();
        }
        self.new_mail_with(mail)
    }

    /// Antworten, Allen antworten, Weiterleiten auf die angezeigte Mail (Vorschau oder Fenster);
    /// ohne geladene Vorschau auf die ausgewählte Mail.
    pub(super) fn respond(&mut self, kind: Kind, pane: super::Pane) -> Task<Message> {
        if let Some(reader) = self.reader(pane)
            && let Some(loaded) = reader.loaded().cloned()
        {
            let summary = reader.summary.clone();
            return self.respond_to(kind, summary, loaded);
        }
        let key = match pane {
            super::Pane::Preview => self.list.selection().first().copied(),
            super::Pane::Window(_) => None,
        };
        let (Some(id), Some(store)) = (key.and_then(|k| self.mail_for_row(k)), self.store.clone())
        else {
            return Task::none();
        };
        let opener = self.opener();
        Task::perform(
            engines::blocking(move || crate::reader::fetch(&store, id, &[], opener.as_ref())),
            move |r| Message::RespondFetched(kind, r),
        )
    }

    pub(super) fn respond_to(
        &mut self,
        kind: Kind,
        summary: Option<franko_store::MessageSummary>,
        loaded: Arc<Loaded>,
    ) -> Task<Message> {
        let location = summary.as_ref().and_then(|s| {
            let (account, folder) = self.folder_by_id(s.folder)?;
            Some((
                account.clone(),
                folder.info.name.clone(),
                folder.state.uidvalidity,
                s.uid,
            ))
        });
        let account_index = summary
            .as_ref()
            .and_then(|s| self.folder_account.get(&s.folder).copied())
            .or_else(|| self.current_account());
        let Some(account) = account_index
            .and_then(|i| self.settings.accounts.get(i))
            .cloned()
        else {
            return Task::none();
        };
        let own: Vec<String> = self
            .settings
            .accounts
            .iter()
            .flat_map(|a| a.identities.iter().map(|i| i.address.clone()))
            .collect();
        let addresses: Vec<String> = account
            .identities
            .iter()
            .map(|i| i.address.clone())
            .collect();
        let identity_index = mime::pick_identity(&loaded.mail, &addresses).unwrap_or(0);
        let Some(identity) = account.identities.get(identity_index).cloned() else {
            return Task::none();
        };
        let origin = location.and_then(|(account, folder, uidvalidity, uid)| {
            Some(Origin {
                account,
                folder,
                uidvalidity: uidvalidity?,
                uid,
                flag: String::new(),
            })
        });
        let tz = self.now().time_zone().clone();
        let draft = compose::start(
            &compose::Start {
                parent: &loaded.mail,
                kind,
                own: &own,
                account: account.id.clone(),
                identity: &identity,
                identity_index,
                origin,
                tz: &tz,
            },
            compose::unique(),
        );
        let mut draft = draft;
        // Bilder des Originals (Antwort auf eine HTML-Mail im Modus Formatiert).
        let originals = compose::adopt_images(&mut draft, &loaded.mail.attachments);
        let (draft, files, forwarded) = match kind {
            Kind::Forward | Kind::ForwardAttached => {
                let attached = kind == Kind::ForwardAttached;
                let (draft, mut files) = forwarded_files(draft, &loaded, attached);
                files.extend(originals);
                let forwarded = Forwarded {
                    mail: loaded.clone(),
                    attached,
                    files: files.iter().map(|f| f.file).collect(),
                };
                (draft, files, Some(forwarded))
            }
            Kind::Reply | Kind::ReplyAll => (draft, originals, None),
        };
        let mut draft = draft;
        let mut files = files;
        files.extend(self.sign(&mut draft, signature::Use::Reply));
        self.crypto_defaults(&mut draft, loaded.was_encrypted());
        self.open_composer(draft, files, forwarded)
    }

    /// Mail aus der Rolle Entwürfe wieder im Verfassen-Fenster öffnen.
    pub(super) fn reopen_draft(
        &mut self,
        summary_folder: franko_store::FolderId,
        loaded: &Loaded,
    ) -> Task<Message> {
        let Some((account, folder)) = self.folder_by_id(summary_folder) else {
            return Task::none();
        };
        let (account, folder) = (account.clone(), folder.info.name.clone());
        let addresses: Vec<String> = self
            .settings
            .accounts
            .iter()
            .find(|a| a.id == account)
            .map(|a| a.identities.iter().map(|i| i.address.clone()).collect())
            .unwrap_or_default();
        let identity = mime::pick_identity(&loaded.mail, &addresses).unwrap_or(0);
        let (mut draft, files) =
            compose::reopen(&loaded.mail, account, identity, folder, compose::unique());
        self.crypto_defaults(&mut draft, loaded.was_encrypted());
        self.open_composer(draft, files, None)
    }

    /// Entwurf ohne Inhalt im Cache: vom Server holen; [`Self::draft_body_arrived`] öffnet ihn.
    pub(super) fn fetch_draft(
        &mut self,
        id: i64,
        folder: franko_store::FolderId,
        uid: u32,
    ) -> Task<Message> {
        let engine = self
            .folder_by_id(folder)
            .and_then(|(account, _)| self.engines.get(account));
        match engine {
            Some(engine) => {
                engine.send(franko_imap::sync::EngineCommand::FetchBody(folder, uid));
                self.pending_draft = Some((id, folder, uid));
                Task::none()
            }
            None => self.show_toast(
                tr("Der Entwurf ist noch nicht geladen – ohne Verbindung geht das nicht.")
                    .to_owned(),
                None,
            ),
        }
    }

    /// Inhalt eines angeforderten Entwurfs ist da (oder fehlt am Server).
    pub(super) fn draft_body_arrived(
        &mut self,
        folder: franko_store::FolderId,
        uid: u32,
        found: bool,
    ) -> Task<Message> {
        let Some((id, f, u)) = self.pending_draft else {
            return Task::none();
        };
        if (f, u) != (folder, uid) {
            return Task::none();
        }
        self.pending_draft = None;
        if !found {
            return self.show_toast(
                tr("Den Entwurf gibt es am Server nicht mehr.").to_owned(),
                None,
            );
        }
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        let opener = self.opener();
        Task::perform(
            engines::blocking(move || crate::reader::fetch(&store, id, &[], opener.as_ref())),
            move |r| Message::DraftFetched(id, r),
        )
    }

    /// Beim Start: Entwürfe, deren Fenster ein Absturz schloss, wieder öffnen.
    pub(super) fn restore_drafts(&mut self, drafts: Vec<(Draft, Vec<DraftFile>)>) -> Task<Message> {
        let tasks: Vec<Task<Message>> = drafts
            .into_iter()
            .map(|(draft, files)| self.open_composer(draft, files, None))
            .collect();
        Task::batch(tasks)
    }

    /// Bekannte Adressen aus dem Cache (höchstens einmal je Minute neu).
    fn load_known(&mut self) -> Task<Message> {
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        let now = unix_now();
        if self.known_at.is_some_and(|t| now - t < 60) {
            return Task::none();
        }
        self.known_at = Some(now);
        Task::perform(
            engines::blocking(move || store.known_addresses(5_000).map_err(|e| e.to_string())),
            Message::KnownLoaded,
        )
    }

    /// Inhalt eines Verfassen-Fensters.
    pub(super) fn compose_view<'a>(
        &'a self,
        window: window::Id,
        c: &'a Composer,
    ) -> iced::Element<'a, Message> {
        let tz = self.now().time_zone().clone();
        let saved = c
            .saved_at
            .and_then(|ts| jiff::Timestamp::from_second(ts).ok())
            .map(|t| t.to_zoned_datetime(tz).strftime("%H:%M").to_string());
        crate::ui::compose_window::view(
            self.ui(),
            window,
            c,
            crate::ui::compose_window::ComposeCtx {
                accounts: &self.settings.accounts,
                signatures: &self.settings.signatures,
                languages: self.spell.ready.then_some(self.spell.languages.as_slice()),
                saved,
                crypto: self.crypto_plan(&c.draft),
            },
        )
    }

    // --------------------------------------------------------------------------------------------
    // Nachrichten

    pub(super) fn compose_update(&mut self, window: window::Id, msg: ComposeMsg) -> Task<Message> {
        // Vorschläge: Kontakte, Adressbücher des Systems und bekannte Adressen (ADR 0015).
        let known = if matches!(msg, ComposeMsg::Input(..)) {
            self.suggestion_pool()
        } else {
            Vec::new()
        };
        if matches!(
            msg,
            ComposeMsg::ToggleSign
                | ComposeMsg::ToggleEncrypt
                | ComposeMsg::SuggestEncrypt(_)
                | ComposeMsg::SignOnly
                | ComposeMsg::LookupKeys
                | ComposeMsg::KeysLooked(..)
                | ComposeMsg::AcceptOffer(..)
                | ComposeMsg::OfferAccepted(_)
                | ComposeMsg::SignPassphrase(_)
                | ComposeMsg::UnlockSigner
                | ComposeMsg::SignerUnlocked(_)
                | ComposeMsg::Locked(_)
        ) {
            return self.compose_crypto(window, msg);
        }
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        let mut changed = true;
        let task = match msg {
            ComposeMsg::From(n) => {
                let choices = compose::identities(&self.settings.accounts);
                if let Some((a, i)) = choices.get(n).copied()
                    && let Some(account) = self.settings.accounts.get(a)
                {
                    c.draft.account = Some(account.id.clone());
                    c.draft.identity = i;
                }
                // Signatur und Sprache folgen der Identität, solange nicht von Hand gewählt.
                let mut signed = Task::none();
                if !c.draft.signature_manual {
                    let wanted = self.identity_signature(&self.composers[&window].draft);
                    signed = self.put_signature(window, wanted);
                }
                let manual = self
                    .composers
                    .get(&window)
                    .is_some_and(|c| c.spell.lang_manual);
                if !manual {
                    let lang = self.composer_language(window);
                    if let Some(c) = self.composers.get_mut(&window) {
                        c.spell.lang = lang;
                    }
                }
                self.crypto_identity_changed(window);
                signed
            }
            ComposeMsg::Signature(id) => {
                c.draft.signature_manual = true;
                self.put_signature(window, id)
            }
            ComposeMsg::Input(field, value) => {
                let old_empty = c.inputs[field.index()].is_empty();
                let (mut chips, rest) = compose::split_input(&value);
                c.draft.recipients[field.index()].append(&mut chips);
                c.emptied = (!old_empty && rest.is_empty()).then_some(field);
                c.inputs[field.index()] = rest;
                refresh_suggestions(c, field, &known);
                c.problem = None;
                Task::none()
            }
            ComposeMsg::Submit(field) => {
                if self.modifiers.command() {
                    return self.compose_update(window, ComposeMsg::Send);
                }
                if c.suggest_field == Some(field) && !c.suggestions.is_empty() {
                    let i = c.highlighted.min(c.suggestions.len() - 1);
                    pick(c, field, i);
                } else {
                    let text = std::mem::take(&mut c.inputs[field.index()]);
                    let (mut chips, _) = compose::split_input(&format!("{text},"));
                    c.draft.recipients[field.index()].append(&mut chips);
                    c.suggestions.clear();
                }
                Task::none()
            }
            ComposeMsg::Pick(field, i) => {
                pick(c, field, i);
                operation::focus(ids::field(field))
            }
            ComposeMsg::RemoveChip(field, i) => {
                let list = &mut c.draft.recipients[field.index()];
                if i < list.len() {
                    list.remove(i);
                }
                Task::none()
            }
            ComposeMsg::ToggleCc => {
                c.draft.show_cc = !c.draft.show_cc;
                changed = false;
                if c.draft.show_cc {
                    operation::focus(ids::CC)
                } else {
                    Task::none()
                }
            }
            ComposeMsg::Subject(s) => {
                c.draft.subject = s;
                Task::none()
            }
            ComposeMsg::SubjectSubmit => {
                changed = false;
                if self.modifiers.command() {
                    return self.compose_update(window, ComposeMsg::Send);
                }
                operation::focus(ids::EDITOR)
            }
            ComposeMsg::Edit(action) => {
                changed = action.is_edit();
                c.editor.perform(action);
                if changed {
                    c.draft.text = c.editor.text();
                }
                Task::none()
            }
            ComposeMsg::Rich(msg) => return self.rich_update(window, msg),
            ComposeMsg::Mode(mode) => return self.switch_mode(window, mode),
            ComposeMsg::Format(format) => {
                if c.draft.mode != EditorMode::Formatted {
                    return Task::none();
                }
                return self.rich_format(window, format);
            }
            ComposeMsg::ForwardAttached(attached) => return self.switch_forward(window, attached),
            ComposeMsg::Attach => {
                changed = false;
                Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title(tr("Dateien anhängen"))
                            .pick_files()
                            .await
                            .map(|files| files.iter().map(|f| f.path().to_path_buf()).collect())
                            .unwrap_or_default()
                    },
                    move |paths| Message::Compose(window, ComposeMsg::Attachments(paths)),
                )
            }
            ComposeMsg::Files(paths) => {
                if paths.is_empty() {
                    return Task::none();
                }
                // Formatiert: Bilder kommen in den Text, alles andere wird angehängt.
                if c.draft.mode == EditorMode::Formatted {
                    let (images, others): (Vec<PathBuf>, Vec<PathBuf>) = paths
                        .into_iter()
                        .partition(|p| compose_rich::is_image_path(p));
                    let images = self.rich_update(window, RichMsg::Images(images));
                    if others.is_empty() {
                        return images;
                    }
                    let Some(c) = self.composers.get_mut(&window) else {
                        return images;
                    };
                    let first = c.draft.next_file.max(1);
                    c.draft.next_file = first + others.len() as i64;
                    return Task::batch([images, self.read_files(window, others, first)]);
                }
                return self.compose_update(window, ComposeMsg::Attachments(paths));
            }
            ComposeMsg::Attachments(paths) => {
                if paths.is_empty() {
                    return Task::none();
                }
                let first = c.draft.next_file.max(1);
                c.draft.next_file = first + paths.len() as i64;
                return self.read_files(window, paths, first);
            }
            ComposeMsg::FilesRead(Ok(files)) => {
                for f in &files {
                    c.draft.files.push(FileRef {
                        file: f.file,
                        name: f.name.clone(),
                        mime: f.mime.clone(),
                        size: f.data.len() as u64,
                        inline: false,
                    });
                }
                c.warnings.clear();
                let probe = self.probe_limit(window);
                return Task::batch([self.after_change(window), probe]);
            }
            ComposeMsg::FilesRead(Err(e)) => {
                changed = false;
                c.problem = Some(trf("Datei nicht angehängt: {error}", &[("error", &e)]));
                Task::none()
            }
            ComposeMsg::RemoveFile(file) => {
                c.draft.files.retain(|f| f.file != file);
                c.warnings.clear();
                if let (Some(store), id) = (self.store.clone(), c.draft.id.clone()) {
                    let task = Task::perform(
                        engines::blocking(move || {
                            store
                                .draft_file_remove(&id, file)
                                .map_err(|e| e.to_string())
                        }),
                        move |r| Message::Compose(window, ComposeMsg::Saved(r)),
                    );
                    return Task::batch([task, self.after_change(window)]);
                }
                Task::none()
            }
            ComposeMsg::Send => {
                return self.send(window, false);
            }
            ComposeMsg::SendAnyway => {
                return self.send(window, true);
            }
            ComposeMsg::Queued(result) => {
                return self.queued(window, result);
            }
            ComposeMsg::SaveDue(serial) => {
                if serial != c.serial {
                    return Task::none();
                }
                let task = self.save_draft_of(window);
                return task;
            }
            ComposeMsg::Saved(result) => {
                changed = false;
                match result {
                    Ok(()) => c.saved_at = Some(unix_now()),
                    Err(e) => tracing::error!(error = %e, "Entwurf nicht gesichert"),
                }
                Task::none()
            }
            ComposeMsg::ServerDue(serial) => {
                if serial != c.server_serial {
                    return Task::none();
                }
                let save = if c.server_dirty && !c.draft.is_empty() {
                    self.save_to_server(window, false)
                } else {
                    Task::none()
                };
                return Task::batch([save, self.schedule_server_save(window)]);
            }
            ComposeMsg::ServerSaved(result) => {
                changed = false;
                if let Err(e) = result {
                    tracing::warn!(error = %e, "Entwurf nicht auf den Server gelegt");
                }
                Task::none()
            }
            ComposeMsg::CloseRequested => {
                changed = false;
                c.commit_inputs();
                if c.draft.is_empty() && c.draft.server.is_none() {
                    return self.close_composer(window, CloseChoice::Discard);
                }
                c.closing = true;
                Task::none()
            }
            ComposeMsg::Close(choice) => {
                return self.close_composer(window, choice);
            }
            ComposeMsg::Key(key, modifiers) => {
                return self.compose_key(window, key, modifiers);
            }
            ComposeMsg::Backspace(field, focused) => {
                changed = false;
                if focused {
                    // Die Rücktaste, die das Feld leerte, löscht noch keinen Chip.
                    if c.inputs[field.index()].is_empty() && c.emptied != Some(field) {
                        changed = c.draft.recipients[field.index()].pop().is_some();
                    }
                    c.emptied = None;
                }
                Task::none()
            }
            ComposeMsg::Limit(limit) => {
                changed = false;
                if let (Some(limit), Some(account)) = (limit, c.draft.account.clone()) {
                    self.smtp_limits.insert(account, limit);
                }
                Task::none()
            }
            // Oben an `compose_crypto` abgegeben.
            ComposeMsg::ToggleSign
            | ComposeMsg::ToggleEncrypt
            | ComposeMsg::SuggestEncrypt(_)
            | ComposeMsg::SignOnly
            | ComposeMsg::LookupKeys
            | ComposeMsg::KeysLooked(..)
            | ComposeMsg::AcceptOffer(..)
            | ComposeMsg::OfferAccepted(_)
            | ComposeMsg::SignPassphrase(_)
            | ComposeMsg::UnlockSigner
            | ComposeMsg::SignerUnlocked(_)
            | ComposeMsg::Locked(_) => {
                changed = false;
                Task::none()
            }
        };
        if changed {
            Task::batch([task, self.after_change(window)])
        } else {
            task
        }
    }

    /// Nach jeder Änderung: Hinweise zurücksetzen, verzögert lokal sichern.
    pub(super) fn after_change(&mut self, window: window::Id) -> Task<Message> {
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        c.confirmed = false;
        c.warnings.clear();
        c.server_dirty = true;
        c.serial += 1;
        let serial = c.serial;
        self.crypto_auto_encrypt(window);
        let save = Task::perform(async { tokio::time::sleep(SAVE_DELAY).await }, move |()| {
            Message::Compose(window, ComposeMsg::SaveDue(serial))
        });
        Task::batch([
            save,
            self.spell_schedule(window),
            self.crypto_auto_lookup(window),
        ])
    }

    // --------------------------------------------------------------------------------------------
    // Signaturen (M11)

    /// Identität eines Entwurfs.
    fn draft_identity(&self, draft: &Draft) -> Option<&franko_core::account::Identity> {
        let account = draft.account.as_ref()?;
        self.settings
            .accounts
            .iter()
            .find(|a| &a.id == account)?
            .identities
            .get(draft.identity)
    }

    /// Antwort/Weiterleitung oder neue Mail?
    fn draft_use(draft: &Draft) -> signature::Use {
        if draft.in_reply_to.is_some() || draft.origin.is_some() {
            signature::Use::Reply
        } else {
            signature::Use::New
        }
    }

    /// Signatur, die die Identität des Entwurfs vorsieht.
    fn identity_signature(&self, draft: &Draft) -> Option<String> {
        let identity = self.draft_identity(draft)?;
        match Self::draft_use(draft) {
            signature::Use::New => identity.signature_new.clone(),
            signature::Use::Reply => identity.signature_reply.clone(),
        }
    }

    /// Setzt beim Öffnen die Signatur der Identität in den Text; gibt die Bilder der Signatur
    /// als neue Dateien des Entwurfs zurück.
    fn sign(&self, draft: &mut Draft, use_: signature::Use) -> Vec<DraftFile> {
        let Some(identity) = self.draft_identity(draft) else {
            return Vec::new();
        };
        let id = match use_ {
            signature::Use::New => identity.signature_new.clone(),
            signature::Use::Reply => identity.signature_reply.clone(),
        };
        // Bringt eine neue Mail schon Text mit (`mailto:`), gehört die Signatur darunter.
        let below = match use_ {
            signature::Use::Reply => identity.reply_below,
            signature::Use::New => !draft.text.is_empty(),
        };
        let mut files = Vec::new();
        if let Some(block) = self.settings.signatures.block(id.as_deref()) {
            draft.text = signature::insert(&draft.text, &block, below);
            if draft.mode == EditorMode::Formatted {
                let blocks = self.signature_blocks(id.as_deref(), Some((draft, &mut files)));
                let doc = compose::sign_rich(draft.rich.take(), blocks);
                draft.text = doc.to_plain();
                draft.rich = Some(doc);
            }
            draft.signature = id;
            draft.signature_block = Some(block);
        }
        files
    }

    /// Blöcke der Signatur `id` für den formatierten Text (mit Trennzeile, wenn gewünscht). Mit
    /// `into` werden ihre Bilder Dateien des Entwurfs (in `files`), sonst Platzhalter (zum
    /// Vergleichen).
    fn signature_blocks(
        &self,
        id: Option<&str>,
        mut into: Option<(&mut Draft, &mut Vec<DraftFile>)>,
    ) -> Vec<richtext::Block> {
        let list = &self.settings.signatures;
        let Some(sig) = signature::find(&list.list, id) else {
            return Vec::new();
        };
        if signature::block(sig, false).is_none() && sig.html.trim().is_empty() {
            return Vec::new();
        }
        let mut blocks = Vec::new();
        if list.separator {
            blocks.push(richtext::Block::paragraph(signature::SEPARATOR));
        }
        blocks.extend(compose::signature_rich(sig, &mut |src| {
            let name = src.strip_prefix("cid:")?;
            let data = self.signature_images.get(name)?;
            let (mime, natural) = franko_mime::pictures::probe(data)?;
            let image = match into.as_mut() {
                Some((draft, files)) => {
                    let file =
                        draft.add_file(name.to_owned(), mime.clone(), data.len() as u64, true);
                    files.push(DraftFile {
                        file,
                        name: name.to_owned(),
                        mime,
                        data: data.to_vec(),
                    });
                    file
                }
                None => 0,
            };
            Some(franko_mime::rich::ImageRef { image, natural })
        }));
        blocks
    }

    /// Tauscht die Signatur im offenen Fenster. Steht der alte Block nicht mehr unverändert im
    /// Text, bleibt der Text, wie er ist.
    fn put_signature(&mut self, window: window::Id, id: Option<String>) -> Task<Message> {
        let new_block = self.settings.signatures.block(id.as_deref());
        let reply_above = self.composers.get(&window).is_some_and(|c| {
            Self::draft_use(&c.draft) == signature::Use::Reply
                && !self.draft_identity(&c.draft).is_some_and(|i| i.reply_below)
        });
        let Some(c) = self.composers.get(&window) else {
            return Task::none();
        };
        if c.draft.signature == id && c.draft.signature_block == new_block {
            return Task::none();
        }
        if c.draft.mode == EditorMode::Formatted {
            // Steht die alte Signatur nicht mehr unverändert im Text, bleibt der Text.
            let current = c.rich.doc().signature_text();
            let had = c.draft.signature_block.is_some();
            let old = Document::new(
                self.signature_blocks(c.draft.signature.as_deref(), None)
                    .into_iter()
                    .map(richtext::Block::signed)
                    .collect(),
            )
            .signature_text();
            let unchanged = if had {
                current == old
            } else {
                current.is_none()
            };
            if !unchanged {
                return Task::none();
            }
            // Bilder der neuen Signatur werden Dateien des Entwurfs.
            let mut files = Vec::new();
            let mut scratch = c.draft.clone();
            let blocks = self.signature_blocks(id.as_deref(), Some((&mut scratch, &mut files)));
            let Some(c) = self.composers.get_mut(&window) else {
                return Task::none();
            };
            c.draft.files = scratch.files;
            c.draft.next_file = scratch.next_file;
            for f in &files {
                c.inline.insert(f.file, Arc::new(f.data.clone()));
            }
            c.rich.replace_signature(blocks);
            c.sync_rich();
            c.draft.signature = id;
            c.draft.signature_block = new_block;
            let Some(c) = self.composers.get(&window) else {
                return Task::none();
            };
            let save = self.save_draft(c, files);
            return Task::batch([save, self.rich_previews(window)]);
        }
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        let text = c.editor.text();
        let replaced = match &c.draft.signature_block {
            Some(old) => signature::swap(&text, old, new_block.as_deref()),
            // Noch keine Signatur: einsetzen, wo sie beim Öffnen gestanden hätte.
            None => new_block
                .as_ref()
                .map(|block| signature::add(&text, block, reply_above)),
        };
        if let Some(new_text) = replaced {
            c.editor = text_editor::Content::with_text(&new_text);
            c.draft.text = new_text;
            c.draft.signature = id;
            c.draft.signature_block = new_block;
        }
        Task::none()
    }

    fn schedule_server_save(&mut self, window: window::Id) -> Task<Message> {
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        c.server_serial += 1;
        let serial = c.server_serial;
        Task::perform(
            async { tokio::time::sleep(SERVER_EVERY).await },
            move |()| Message::Compose(window, ComposeMsg::ServerDue(serial)),
        )
    }

    /// Tasten im Verfassen-Fenster, die kein Widget verbraucht hat.
    fn compose_key(&mut self, window: window::Id, key: Key, modifiers: Modifiers) -> Task<Message> {
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        match key.as_ref() {
            _ if super::is_menu_key(&key, modifiers)
                && c.draft.mode != franko_core::account::EditorMode::Formatted =>
            {
                self.spell_context(window, None)
            }
            Key::Named(Named::Enter) if modifiers.command() => {
                self.compose_update(window, ComposeMsg::Send)
            }
            Key::Named(Named::Escape) => {
                if c.closing {
                    c.closing = false;
                    Task::none()
                } else if c.spell.menu.is_some() || c.rich_menu.is_some() {
                    c.spell.menu = None;
                    c.rich_menu = None;
                    Task::none()
                } else if c.link.is_some() {
                    c.link = None;
                    operation::focus(ids::EDITOR)
                } else if !c.suggestions.is_empty() {
                    c.suggestions.clear();
                    Task::none()
                } else {
                    self.compose_update(window, ComposeMsg::CloseRequested)
                }
            }
            Key::Named(Named::ArrowDown | Named::ArrowUp) if !c.suggestions.is_empty() => {
                let n = c.suggestions.len();
                c.highlighted = if key == Key::Named(Named::ArrowDown) {
                    (c.highlighted + 1) % n
                } else {
                    (c.highlighted + n - 1) % n
                };
                Task::none()
            }
            Key::Named(Named::Tab) => {
                // Vorschlag übernehmen bzw. Getipptes wird Chip; der Fokus wandert weiter.
                if let Some(field) = c.suggest_field
                    && !c.suggestions.is_empty()
                {
                    let i = c.highlighted.min(c.suggestions.len() - 1);
                    pick(c, field, i);
                } else {
                    c.commit_inputs();
                }
                let next = crate::ui::focus::cycle(window, !modifiers.shift());
                Task::batch([next, self.after_change(window)])
            }
            _ => Task::none(),
        }
    }

    /// Rücktaste in einem Feld (vom Feld verbraucht): ist es leer, geht der letzte Chip.
    pub(super) fn compose_backspace(&mut self, window: window::Id) -> Task<Message> {
        if !self.composers.contains_key(&window) {
            return Task::none();
        }
        Task::batch(Field::ALL.map(|f| {
            operation::is_focused(ids::field(f))
                .map(move |focused| Message::Compose(window, ComposeMsg::Backspace(f, focused)))
        }))
    }

    /// Wechsel zwischen Weiterleiten im Text und als Anhang: Der eigene Text bleibt, Block und
    /// Dateien der Weiterleitung werden getauscht.
    fn switch_forward(&mut self, window: window::Id, attached: bool) -> Task<Message> {
        let tz = self.now().time_zone().clone();
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        let Some(fw) = c.forwarded.as_mut() else {
            return Task::none();
        };
        if fw.attached == attached {
            return Task::none();
        }
        fw.attached = attached;
        let mail = fw.mail.clone();
        let old = std::mem::take(&mut fw.files);
        c.draft.files.retain(|f| !old.contains(&f.file));
        let (with, files) = forwarded_files(
            Draft {
                next_file: c.draft.next_file,
                ..Draft::default()
            },
            &mail,
            attached,
        );
        c.draft.next_file = with.next_file;
        c.draft.files.extend(with.files);
        if let Some(fw) = c.forwarded.as_mut() {
            fw.files = files.iter().map(|f| f.file).collect();
        }
        let mut files = files;
        if c.draft.mode == EditorMode::Formatted {
            let mut blocks = compose::before_forward_rich(c.rich.doc());
            if !attached {
                blocks.push(richtext::Block::paragraph(""));
                blocks.extend(compose::forward_blocks(&mail.mail, &tz));
            }
            c.draft.rich = Some(Document::new(blocks));
            // Bilder eines HTML-Originals gehören zur Weiterleitung.
            let adopted = compose::adopt_images(&mut c.draft, &mail.mail.attachments);
            for f in &adopted {
                c.inline.insert(f.file, Arc::new(f.data.clone()));
            }
            files.extend(adopted);
            if let Some(fw) = c.forwarded.as_mut() {
                fw.files = files.iter().map(|f| f.file).collect();
            }
            let doc = c.draft.rich.clone().unwrap_or_default();
            c.set_rich(doc);
        } else {
            let own = compose::before_forward(&c.draft.text).trim_end().to_owned();
            c.draft.text = if attached {
                own
            } else {
                format!("{own}\n\n{}", compose::forward_block(&mail.mail, &tz))
            };
            c.editor = text_editor::Content::with_text(&c.draft.text);
        }
        let id = c.draft.id.clone();
        let draft = c.draft.clone();
        let seal = self.seal_key(&draft);
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        let now = unix_now();
        let job = Task::perform(
            engines::blocking(move || {
                for f in old {
                    store.draft_file_remove(&id, f).map_err(|e| e.to_string())?;
                }
                for f in &files {
                    super::compose_crypto::put_file(&store, &id, f, now, seal.as_ref())?;
                }
                Ok(())
            }),
            move |r| Message::Compose(window, ComposeMsg::Saved(r)),
        );
        Task::batch([job, self.after_change(window)])
    }

    /// Liest Dateien (Knopf, Drag & Drop) und legt sie zum Entwurf.
    fn read_files(&mut self, window: window::Id, paths: Vec<PathBuf>, first: i64) -> Task<Message> {
        let (Some(store), Some(c)) = (self.store.clone(), self.composers.get(&window)) else {
            return Task::none();
        };
        let id = c.draft.id.clone();
        let now = unix_now();
        Task::perform(
            engines::blocking(move || {
                let mut out = Vec::new();
                for (n, path) in paths.iter().enumerate() {
                    let data = std::fs::read(path).map_err(|e| e.to_string())?;
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| tr("Anhang").to_owned());
                    let file = DraftFile {
                        file: first + n as i64,
                        mime: mime_for(&name).to_owned(),
                        name,
                        data,
                    };
                    store
                        .draft_file_put(&id, &file, now)
                        .map_err(|e| e.to_string())?;
                    out.push(file);
                }
                Ok(out)
            }),
            move |r| Message::Compose(window, ComposeMsg::FilesRead(r)),
        )
    }

    /// Fragt das Größenlimit des Postausgangs ab (einmal je Konto).
    fn probe_limit(&mut self, window: window::Id) -> Task<Message> {
        let Some(account) = self
            .composers
            .get(&window)
            .and_then(|c| c.draft.account.clone())
        else {
            return Task::none();
        };
        if self.smtp_limits.contains_key(&account) || !self.limit_probed.insert(account.clone()) {
            return Task::none();
        }
        let Some(acc) = self.settings.accounts.iter().find(|a| a.id == account) else {
            return Task::none();
        };
        if acc.smtp.host.trim().is_empty() {
            return Task::none();
        }
        let mut cfg = franko_smtp::SmtpConfig::from_server(&acc.smtp);
        // Server mit TLS-Client-Auth lassen ohne Zertifikat nicht einmal `EHLO` zu (M13).
        let identity = acc.smtp.client_cert.is_some().then(|| {
            let secrets = self.secrets.clone();
            (secrets, acc.clone())
        });
        Task::perform(
            async move {
                if let Some((Some(secrets), account)) = identity {
                    cfg.trust.client =
                        crate::access::client_identity(secrets, &account, Protocol::Smtp).await;
                }
                franko_smtp::probe_size(&cfg).await.ok().flatten()
            },
            move |limit| Message::Compose(window, ComposeMsg::Limit(limit)),
        )
    }

    // --------------------------------------------------------------------------------------------
    // Sichern

    /// Lokal sichern: Entwurf als JSON und (neue) Dateien.
    fn save_draft(&self, c: &Composer, files: Vec<DraftFile>) -> Task<Message> {
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        let draft = c.draft.clone();
        if !self.may_store(&draft) {
            tracing::warn!("vertraulicher Entwurf ohne eigenen Schlüssel – nicht abgelegt");
            return Task::none();
        }
        let seal = self.seal_key(&draft);
        let id = c.draft.id.clone();
        let now = unix_now();
        let (writes, ticket) = (self.draft_writes.clone(), self.draft_writes.ticket());
        Task::perform(
            engines::blocking(move || {
                let json = compose::draft_json(&draft, seal.as_ref().map(|(c, k)| (c, k)))?;
                // Dateien immer: sie gehören zum Entwurf und werden nur ergänzt.
                for f in &files {
                    super::compose_crypto::put_file(&store, &id, f, now, seal.as_ref())?;
                }
                writes.run(&id, ticket, || {
                    store.draft_save(&id, &json, now).map_err(|e| e.to_string())
                })?;
                Ok(())
            }),
            |r: Result<(), String>| match r {
                Ok(()) => Message::Noop,
                Err(e) => {
                    tracing::error!(error = %e, "Entwurf nicht gesichert");
                    Message::Noop
                }
            },
        )
    }

    fn save_draft_of(&self, window: window::Id) -> Task<Message> {
        let (Some(store), Some(c)) = (self.store.clone(), self.composers.get(&window)) else {
            return Task::none();
        };
        let draft = c.draft.clone();
        if !self.may_store(&draft) {
            return Task::none();
        }
        let seal = self.seal_key(&draft);
        let id = c.draft.id.clone();
        let now = unix_now();
        let (writes, ticket) = (self.draft_writes.clone(), self.draft_writes.ticket());
        Task::perform(
            engines::blocking(move || {
                let json = compose::draft_json(&draft, seal.as_ref().map(|(c, k)| (c, k)))?;
                writes
                    .run(&id, ticket, || {
                        store.draft_save(&id, &json, now).map_err(|e| e.to_string())
                    })
                    .map(|_| ())
            }),
            move |r| Message::Compose(window, ComposeMsg::Saved(r)),
        )
    }

    /// Ziel einer Rolle eines Kontos (Name des Standardziels).
    pub(super) fn role_target(
        &self,
        account: &franko_core::account::AccountId,
        role: Role,
    ) -> Option<String> {
        let target = self.roles.get(account)?.target(role)?;
        self.folder_by_id(target).map(|(_, f)| f.info.name.clone())
    }

    /// Entwurf auf den Server (Standardziel der Rolle Entwürfe); die vorige Fassung geht weg.
    /// `closing`: danach den lokalen Entwurf löschen (Fenster wird geschlossen). Ohne Konto oder
    /// Rolle Entwürfe bleibt er lokal und öffnet sich beim nächsten Start wieder.
    fn save_to_server(&mut self, window: window::Id, closing: bool) -> Task<Message> {
        let Some(c) = self.composers.get(&window) else {
            return Task::none();
        };
        let Some(account) = c.draft.account.clone() else {
            return Task::none();
        };
        if !self.may_store(&c.draft) {
            return Task::none();
        }
        let Some(folder) = self.role_target(&account, Role::Drafts) else {
            tracing::info!("Keine Rolle Entwürfe – Entwurf bleibt lokal");
            return Task::none();
        };
        let Some(identity) = self
            .settings
            .accounts
            .iter()
            .find(|a| a.id == account)
            .and_then(|a| a.identities.get(c.draft.identity))
            .cloned()
        else {
            return Task::none();
        };
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        c.server_dirty = false;
        c.draft.saves += 1;
        let old = c.draft.server.take();
        let unique = format!("{}.{}", c.draft.id, c.draft.saves);
        let message_id = mime::message_id(&identity.address, &unique);
        c.draft.server = Some(compose::ServerCopy {
            account: account.clone(),
            folder: folder.clone(),
            message_id: message_id.trim_matches(['<', '>']).to_owned(),
        });
        let draft = c.draft.clone();
        let seal = self.seal_key(&draft);
        let hide_subject = self.settings.crypto.encrypt_subject;
        let opener = self.opener();
        let now = unix_now();
        let (writes, ticket) = (self.draft_writes.clone(), self.draft_writes.ticket());
        let save = if closing {
            Task::none()
        } else {
            self.save_draft_of(window)
        };
        let job = Task::perform(
            engines::blocking(move || {
                let files = super::compose_crypto::draft_files(&store, &draft.id, opener.as_ref())?;
                let mail = compose::outgoing(&draft, &identity, files, now, &unique, true)
                    .map_err(|p| p.text())?;
                let mut raw = mime::build(&mail, Purpose::Draft).map_err(|e| e.to_string())?;
                // Verschlüsselte Entwürfe liegen auch am Server nur verschlüsselt (an den
                // eigenen Schlüssel).
                if let Some((crypto, own)) = &seal {
                    let req = crate::crypto::ProtectRequest {
                        method: own.method,
                        sign: None,
                        encrypt_to: Some(&[]),
                        own: Some(own),
                        protect_headers: hide_subject,
                        gossip: false,
                    };
                    raw = crypto
                        .protect_with(&raw, &req, None)
                        .map_err(|e| e.message())?;
                }
                store
                    .queue_append(
                        &account,
                        &folder,
                        &raw,
                        &["\\Draft".to_owned(), "\\Seen".to_owned()],
                        now,
                    )
                    .map_err(|e| e.to_string())?;
                if let Some(old) = old {
                    store
                        .enqueue(
                            &old.account,
                            &Action::RemoveDraft {
                                folder: old.folder,
                                message_id: old.message_id,
                            },
                            now,
                        )
                        .map_err(|e| e.to_string())?;
                }
                if closing {
                    // Das `Append` hält eine eigene Kopie.
                    writes.run(&draft.id, ticket, || {
                        store.draft_delete(&draft.id).map_err(|e| e.to_string())
                    })?;
                }
                Ok(account)
            }),
            move |r: Result<franko_core::account::AccountId, String>| match r {
                Ok(account) => Message::QueueChanged(account),
                Err(e) => Message::Compose(window, ComposeMsg::ServerSaved(Err(e))),
            },
        );
        Task::batch([save, job])
    }

    /// Fenster schließen: Entwurf behalten (Server), verwerfen oder weiter schreiben.
    fn close_composer(&mut self, window: window::Id, choice: CloseChoice) -> Task<Message> {
        let Some(c) = self.composers.get_mut(&window) else {
            return window::close(window);
        };
        match choice {
            CloseChoice::Cancel => {
                c.closing = false;
                Task::none()
            }
            CloseChoice::Keep => {
                c.closing = false;
                let save = if c.server_dirty || c.draft.server.is_none() {
                    // Lädt hoch und löscht danach den lokalen Entwurf (in einem Schritt).
                    self.save_to_server(window, true)
                } else {
                    let id = Some(c.draft.id.clone());
                    self.drop_local_draft(id, None)
                };
                self.composers.remove(&window);
                Task::batch([save, window::close(window)])
            }
            CloseChoice::Discard => {
                let c = self.composers.remove(&window);
                let (id, server) = c.map(|c| (c.draft.id, c.draft.server)).unzip();
                Task::batch([
                    self.drop_local_draft(id, server.flatten()),
                    window::close(window),
                ])
            }
        }
    }

    /// Lokalen Entwurf löschen (nach dem Hochladen bzw. Verwerfen), optional auch die Fassung
    /// auf dem Server.
    fn drop_local_draft(
        &self,
        id: Option<String>,
        server: Option<compose::ServerCopy>,
    ) -> Task<Message> {
        let (Some(store), Some(id)) = (self.store.clone(), id) else {
            return Task::none();
        };
        let now = unix_now();
        let (writes, ticket) = (self.draft_writes.clone(), self.draft_writes.ticket());
        Task::perform(
            engines::blocking(move || {
                // Erst nach dem eingereihten Hochladen: das `Append` hält eine eigene Kopie.
                writes.run(&id, ticket, || {
                    store.draft_delete(&id).map_err(|e| e.to_string())
                })?;
                if let Some(s) = server {
                    store
                        .enqueue(
                            &s.account,
                            &Action::RemoveDraft {
                                folder: s.folder,
                                message_id: s.message_id,
                            },
                            now,
                        )
                        .map_err(|e| e.to_string())?;
                    return Ok(Some(s.account));
                }
                Ok(None)
            }),
            |r: Result<Option<franko_core::account::AccountId>, String>| match r {
                Ok(Some(account)) => Message::QueueChanged(account),
                Ok(None) => Message::Noop,
                Err(e) => {
                    tracing::error!(error = %e, "Entwurf nicht gelöscht");
                    Message::Noop
                }
            },
        )
    }

    // --------------------------------------------------------------------------------------------
    // Senden

    fn send(&mut self, window: window::Id, anyway: bool) -> Task<Message> {
        let delay = self.settings.writing.send_delay;
        let limit = self
            .composers
            .get(&window)
            .and_then(|c| c.draft.account.as_ref())
            .and_then(|a| self.smtp_limits.get(a).copied());
        let accounts = self.settings.accounts.clone();
        let checks = (
            self.settings.writing.check_subject,
            self.settings.writing.check_attachment,
        );
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        if c.sending {
            return Task::none();
        }
        c.commit_inputs();
        if c.draft.mode == EditorMode::Formatted {
            c.sync_rich();
        } else {
            c.draft.text = c.editor.text();
        }
        let account = c
            .draft
            .account
            .as_ref()
            .and_then(|id| accounts.iter().find(|a| &a.id == id));
        let Some(identity) = account.and_then(|a| a.identities.get(c.draft.identity)) else {
            c.problem = Some(compose::Problem::NoIdentity.text());
            return Task::none();
        };
        // Empfänger zuerst: das hilft nicht durch „trotzdem senden“.
        let check = compose::outgoing(&c.draft, identity, Vec::new(), 0, "x", false);
        if let Err(p) = check {
            c.problem = Some(p.text());
            return Task::none();
        }
        c.problem = None;
        let mut warnings = compose::warnings(&c.draft, limit);
        warnings.retain(|w| match w {
            Warning::EmptySubject => checks.0,
            Warning::MissingAttachment => checks.1,
            _ => true,
        });
        if !warnings.is_empty() && !(anyway || c.confirmed) {
            c.warnings = warnings;
            c.confirmed = true;
            return Task::none();
        }
        let Some(account) = account.cloned() else {
            return Task::none();
        };
        let identity = identity.clone();
        let draft = c.draft.clone();
        // Signieren/Verschlüsseln (M12): mit eingeschaltetem „Verschlüsseln“ geht nie etwas
        // im Klartext hinaus.
        let protect = match self.crypto_send_check(&draft) {
            Ok(p) => p,
            Err(e) => {
                if let Some(c) = self.composers.get_mut(&window) {
                    c.problem = Some(e);
                }
                return Task::none();
            }
        };
        let announce = self.crypto_announce(&draft);
        let seal = self.seal_key(&draft);
        let opener = self.opener();
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        c.sending = true;
        let sent_folder = account
            .save_sent_copy
            .then(|| self.role_target(&account.id, Role::Sent))
            .flatten();
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        let now = unix_now();
        let (writes, ticket) = (self.draft_writes.clone(), self.draft_writes.ticket());
        Task::perform(
            engines::blocking(move || {
                Ok((|| -> Result<i64, super::compose_crypto::SendFail> {
                    let json = compose::draft_json(&draft, seal.as_ref().map(|(c, k)| (c, k)))?;
                    writes.run(&draft.id, ticket, || {
                        store
                            .draft_save(&draft.id, &json, now)
                            .map_err(|e| e.to_string())
                    })?;
                    let files =
                        super::compose_crypto::draft_files(&store, &draft.id, opener.as_ref())?;
                    let unique = compose::unique();
                    let mut mail = compose::outgoing(&draft, &identity, files, now, &unique, false)
                        .map_err(|p| p.text())?;
                    // Eigener OpenPGP-Schlüssel (ADR 0023): als Anhang vor dem Bauen, als
                    // Kopfzeilen danach.
                    let announced = announce.as_ref().and_then(|a| Some((a, a.load()?)));
                    if let Some((a, k)) = &announced {
                        a.attach_to(k, &mut mail);
                    }
                    let mut raw = mime::build(&mail, Purpose::Send).map_err(|e| e.to_string())?;
                    let mut copy = match &sent_folder {
                        Some(_) => {
                            Some(mime::build(&mail, Purpose::Copy).map_err(|e| e.to_string())?)
                        }
                        None => None,
                    };
                    if let Some((a, k)) = &announced {
                        raw = a.headers(k, &raw);
                        copy = copy.map(|c| a.headers(k, &c));
                    }
                    let (sender, rcpts) = mime::envelope(&mail).map_err(|e| e.to_string())?;
                    let (raw, copy) = match &protect {
                        Some(p) => p.protect(&raw, copy.as_deref(), &rcpts)?,
                        None => (raw, copy),
                    };
                    // Mit geschütztem Betreff steht er auch im Postausgang nicht im Klartext.
                    let subject = if protect.as_ref().is_some_and(|p| p.hides_subject()) {
                        franko_crypto::mime::OBSCURED_SUBJECT
                    } else {
                        draft.subject.as_str()
                    };
                    let mut after = Vec::new();
                    if let Some(o) = &draft.origin
                        && o.account == account.id
                    {
                        after.push(Action::SetFlags {
                            folder: o.folder.clone(),
                            uidvalidity: o.uidvalidity,
                            uid: o.uid,
                            add: vec![o.flag.clone()],
                            remove: Vec::new(),
                        });
                    }
                    if let Some(s) = &draft.server
                        && s.account == account.id
                    {
                        after.push(Action::RemoveDraft {
                            folder: s.folder.clone(),
                            message_id: s.message_id.clone(),
                        });
                    }
                    let id = store
                        .outbox_add(&NewOutgoing {
                            account: Some(&account.id),
                            draft: Some(&draft.id),
                            sender: &sender,
                            recipients: &rcpts,
                            raw: &raw,
                            copy: copy.as_deref().zip(sent_folder.as_deref()),
                            after: &after,
                            subject,
                            recipients_text: &compose::recipients_text(&draft),
                            now,
                            not_before: now + i64::from(delay),
                        })
                        .map_err(|e| e.to_string())?;
                    Ok(id)
                })())
            }),
            move |r| match r
                .map_err(super::compose_crypto::SendFail::from)
                .and_then(|r| r)
            {
                Ok(id) => Message::Compose(window, ComposeMsg::Queued(Ok(id))),
                Err(super::compose_crypto::SendFail::Text(e)) => {
                    Message::Compose(window, ComposeMsg::Queued(Err(e)))
                }
                Err(super::compose_crypto::SendFail::Locked(key)) => {
                    Message::Compose(window, ComposeMsg::Locked(key))
                }
            },
        )
    }

    /// Im Postausgang: Fenster zu, bei Verzögerung „Rückgängig“ anbieten, sonst gleich senden.
    fn queued(&mut self, window: window::Id, result: Result<i64, String>) -> Task<Message> {
        let id = match result {
            Ok(id) => id,
            Err(e) => {
                if let Some(c) = self.composers.get_mut(&window) {
                    c.sending = false;
                    c.problem = Some(trf("Nicht gesendet: {error}", &[("error", &e)]));
                }
                return Task::none();
            }
        };
        self.composers.remove(&window);
        let delay = self.settings.writing.send_delay;
        let mut tasks = vec![window::close(window), self.load_outbox()];
        if delay > 0 {
            tasks.push(self.show_send_toast(id, delay));
            tasks.push(Task::perform(
                async move { tokio::time::sleep(Duration::from_secs(u64::from(delay))).await },
                |()| Message::Outbox(super::OutboxMsg::Kick),
            ));
        } else {
            tasks.push(Task::done(Message::Outbox(super::OutboxMsg::Kick)));
        }
        Task::batch(tasks)
    }
}

/// Nimmt den hervorgehobenen Vorschlag als Chip.
fn pick(c: &mut Composer, field: Field, i: usize) {
    if let Some(k) = c.suggestions.get(i) {
        c.draft.recipients[field.index()].push(compose::known_chip(k));
        c.inputs[field.index()].clear();
    }
    c.suggestions.clear();
    c.suggest_field = None;
    c.highlighted = 0;
}

fn refresh_suggestions(c: &mut Composer, field: Field, known: &[KnownAddress]) {
    let taken: Vec<String> = c.draft.recipients.iter().flatten().cloned().collect();
    c.suggestions = compose::suggest(known, &c.inputs[field.index()], &taken, SUGGESTIONS);
    c.suggest_field = (!c.suggestions.is_empty()).then_some(field);
    c.highlighted = 0;
}

/// Dateien eines weitergeleiteten Originals: seine Anhänge (im Text) oder es selbst (als
/// Anhang). Legt sie in `draft.files` ab.
fn forwarded_files(mut draft: Draft, loaded: &Loaded, attached: bool) -> (Draft, Vec<DraftFile>) {
    let mut files = Vec::new();
    let mut push = |draft: &mut Draft, name: String, mime: String, data: Vec<u8>| {
        let file = draft.next_file.max(1);
        draft.next_file = file + 1;
        draft.files.push(FileRef {
            file,
            name: name.clone(),
            mime: mime.clone(),
            size: data.len() as u64,
            inline: false,
        });
        files.push(DraftFile {
            file,
            name,
            mime,
            data,
        });
    };
    if attached {
        let subject = loaded.mail.subject.clone().unwrap_or_default();
        let name = franko_mime::sanitize_file_name(if subject.trim().is_empty() {
            tr("Weitergeleitet")
        } else {
            subject.trim()
        });
        push(
            &mut draft,
            format!("{name}.eml"),
            "message/rfc822".to_owned(),
            loaded.raw.clone(),
        );
    } else {
        for a in loaded.mail.attachments.iter().filter(|a| !a.inline) {
            push(&mut draft, a.name.clone(), a.mime.clone(), a.data.clone());
        }
    }
    (draft, files)
}

/// MIME-Typ nach der Dateiendung (die verbreiteten; sonst `application/octet-stream`).
pub fn mime_for(name: &str) -> &'static str {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "txt" | "md" => "text/plain",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "zip" => "application/zip",
        "eml" => "message/rfc822",
        "ics" => "text/calendar",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        _ => "application/octet-stream",
    }
}

/// Liest offene Entwürfe beim Start (Absturz), mit Dateien.
pub(super) fn open_drafts(
    store: &Store,
    opener: Option<&crate::crypto::Opener>,
) -> Result<Vec<(Draft, Vec<DraftFile>)>, String> {
    let mut out = Vec::new();
    for (id, json) in store.open_drafts().map_err(|e| e.to_string())? {
        // Versiegelte Entwürfe, die sich (noch) nicht öffnen lassen, bleiben im Cache.
        let mut draft = match compose::parse_draft(&json, opener) {
            Ok(d) => d,
            Err(e) if json.contains("\"sealed\"") => {
                tracing::warn!(error = %e, "Verschlüsselter Entwurf nicht geöffnet");
                continue;
            }
            Err(_) => Draft::default(),
        };
        draft.id = id.clone();
        let files = match super::compose_crypto::draft_files(store, &id, opener) {
            Ok(f) => f,
            Err(e) => {
                tracing::warn!(error = %e, "Dateien eines Entwurfs nicht geöffnet");
                continue;
            }
        };
        // Dateien, die gesichert wurden, bevor der Entwurf sie kannte.
        for f in &files {
            if !draft.files.iter().any(|r| r.file == f.file) {
                draft.files.push(FileRef {
                    file: f.file,
                    name: f.name.clone(),
                    mime: f.mime.clone(),
                    size: f.data.len() as u64,
                    inline: false,
                });
            }
        }
        draft.next_file = draft
            .next_file
            .max(files.iter().map(|f| f.file + 1).max().unwrap_or(1));
        out.push((draft, files));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::DraftWrites;

    #[test]
    fn a_later_planned_write_is_never_overwritten() {
        let writes = DraftWrites::default();
        let first = writes.ticket();
        let second = writes.ticket();
        let mut value = "";
        // Der später geplante Vorgang läuft zuerst …
        let r = writes.run("d1", second, || {
            value = "neu";
            Ok::<_, String>(())
        });
        assert_eq!(r, Ok(Some(())));
        // … der frühere kommt danach und wird übergangen.
        let r = writes.run("d1", first, || {
            value = "alt";
            Ok::<_, String>(())
        });
        assert_eq!(r, Ok(None));
        assert_eq!(value, "neu");
        // Andere Entwürfe sind unabhängig.
        assert_eq!(
            writes.run("d2", first, || Ok::<_, String>(())),
            Ok(Some(()))
        );
    }
}
