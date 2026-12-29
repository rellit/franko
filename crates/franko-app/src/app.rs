//! Zustand, Nachrichten und Ablauf der Anwendung (Iced-Daemon mit mehreren Fenstern).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use franko_core::account::{AccountId, Protocol};
use franko_core::i18n::{tr, trf};
use franko_core::keys::Keymap;
use franko_core::mailto::Mailto;
use franko_core::secret::Secret;
use franko_core::settings::{ColorScheme, MarkRead, Mode, Settings};
use franko_core::undo::UndoStack;
use franko_imap::sync::{Activity, Attention, EngineCommand, EngineConfig, EngineHandle, Event};
use franko_secrets::{MemoryStore, SecretKey, SecretStore, StoreKind};
use franko_store::{Folder, FolderId, MessageSummary, SortKey, Store};
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::widget::operation::{self, AbsoluteOffset};
use iced::widget::scrollable;
use iced::{Element, Size, Subscription, Task, Theme, window};
use jiff::ZonedDateTime;

use crate::folders::{self, Role};
use crate::reader::{
    self, Fetched, Filter, ListPage, ListState, Loaded, MailState, MailWindow, ReadView, Reader,
    Source,
};
use crate::settings_file;
use crate::sync::{self as engines, CacheLocation, SyncStatus, SyncUpdate};
use crate::theme::{Palettes, Tokens};
use crate::ui::passwords_window::{PasswordEntry, PasswordPrompt, PromptKind};
use crate::ui::{self, Ui};
use crate::ui::{mail_view, main_window, virtual_list};
use crate::wizard::{self, Wizard, WizardMessage};

mod about;
mod actions;
mod compose;
pub mod compose_crypto;
pub mod compose_rich;
pub mod contacts;
mod geometry;
mod html;
pub mod identities;
pub mod keys;
pub mod layout;
mod outbox;
pub mod own_keys;
mod roles;
mod search;
pub mod signatures;
pub mod spell;
mod system;
mod threads;
pub use about::{AboutMsg, AboutState, AboutTab};
pub use actions::{
    ActionMsg, Applied, CANCEL, CONFIRM_DELETE, CONFIRM_MOVE, Confirm, DragMsg, FolderForm,
    FolderVerb, Origin, TOAST_SECS, Toast, UNDO, shortcut_of,
};
pub use compose::{CloseChoice, ComposeMsg, Composer, Forwarded, ids as compose_ids};
pub use html::{HtmlMsg, Release};
pub use layout::{Layout, LayoutMsg};
pub use outbox::{OutboxMsg, Report, backoff};
pub use roles::{AssignForm, RoleMsg};
pub use search::{
    ALL_ACCOUNTS, AccountChoice, PERIODS, Period, SCOPES, Scope, SearchMsg, SearchState,
};
pub use system::{AfterStop, Shown, SystemMsg};
pub use threads::ThreadMsg;

/// Welche Art Fenster eine Fenster-ID ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Main,
    Settings,
    AccountWizard,
    Passwords,
    /// Eine Mail im eigenen Fenster (Zustand in `Franko::mail_windows`).
    Mail,
    /// Verfassen (Zustand in `Franko::composers`).
    Compose,
    /// Über Franko (M14).
    About,
}

/// Wo eine Mail angezeigt wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pane {
    Preview,
    Window(window::Id),
}

/// Bereich des Hauptfensters mit dem Tastaturfokus (Tab wechselt).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Area {
    Folders,
    #[default]
    List,
    Preview,
}

/// Aktionen in einer angezeigten Mail.
#[derive(Debug, Clone)]
pub enum ReaderMsg {
    View(ReadView),
    /// „…“-Menü im Kopf öffnen bzw. schließen.
    Menu(bool),
    ToggleEmbedded(usize),
    /// Linkziel unter dem Mauszeiger.
    Hover(Option<String>),
    /// Vorschauen der Bild-Anhänge einer Mail (ID) sind fertig.
    Thumbs(i64, Vec<(usize, iced::widget::image::Handle)>),
    /// Liste der Anhänge auf- bzw. zuklappen.
    Files(bool),
    OpenAttachment(usize),
    SaveAttachment(usize),
    SaveAll,
    SaveSource,
    /// Nur im eigenen Fenster: vorige/nächste Mail der Liste.
    Previous,
    Next,
    /// Details unter dem Siegel auf- bzw. zuklappen (M12).
    Seal,
    /// Passphrase für einen gesperrten Schlüssel eingeben.
    Passphrase(String),
    /// Passphrase im Schlüsselbund merken.
    Remember(bool),
    Unlock,
    Unlocked(Result<(), String>),
    /// Fingerprint bestätigt (OpenPGP) bzw. Zertifikat vertraut (S/MIME) – oder zurück.
    Trust(franko_crypto::KeyRef, bool),
    /// Nach einem Schlüsselwechsel den neuen Schlüssel für die Adresse annehmen.
    AcceptKey(String, franko_crypto::KeyRef),
    /// Mitgeschickten Schlüssel übernehmen, ablehnen bzw. das Ablehnen zurücknehmen
    /// (Adresse, Fingerabdruck; ADR 0023).
    AcceptOffer(String, String),
    RejectOffer(String, String),
    RestoreOffer(String, String),
    OfferRejected(Result<(String, String), String>),
    /// Vertrauen geändert; die Mail wird neu geprüft.
    TrustChanged(Result<(), String>),
    /// **Schlüssel suchen** für einen fehlenden Signaturschlüssel (Fingerabdruck oder Key-ID aus
    /// der Signatur, Absenderadresse).
    LookupSigner(String, Option<String>),
    SignerLooked(bool),
    /// Leisten zu eigenen Schlüsseln (Bestätigungen, Setup Message; M17 Teil C).
    KeyMail(own_keys::KeyMailMsg),
}

/// Was gespeichert wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveWhat {
    Attachment(usize),
    /// Alle Anhänge in einen Ordner.
    All,
    /// Die Rohmail als `.eml`.
    Source,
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
    /// Zeit, nach fälligen Schlüsseln zum Aktualisieren zu sehen (ADR 0023).
    KeyRefresh,
    KeyRefreshPlan(Vec<franko_core::keyrefresh::Candidate>),
    /// Ein Schlüssel ist aktualisiert (Fingerprint).
    KeyRefreshed(String),
    WindowOpened(window::Id, WindowKind),
    WindowClosed(window::Id),
    OpenSettings,
    /// Einstellungen auf der Seite **Schlüssel & Zertifikate** öffnen (etwa vom Hinweis auf den
    /// Ablauf im Verfassen-Fenster).
    OpenKeysPage,
    /// Einstellungen und Desktop-Integration aus M14.
    System(SystemMsg),
    /// Fenster „Über Franko“.
    About(AboutMsg),
    /// Anwenderhilfe zu einem Thema im Browser öffnen.
    Help(crate::help::Topic),
    ColorSchemeSelected(ColorScheme),
    /// Einstellung „Sprache“ (wirkt sofort).
    LanguageSelected(franko_core::i18n::Language),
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
    /// Schlüsselablage geöffnet (oder nicht, M12).
    CryptoReady(Result<crate::crypto::Crypto, String>),
    /// Ergebnis der Update-Prüfung (M15).
    UpdateChecked(Option<crate::updates::Release>),
    /// Hinweis auf die neue Version: Release-Seite öffnen bzw. ausblenden.
    OpenUpdate,
    DismissUpdate,
    /// Einstellungen → Schlüssel & Zertifikate.
    Keys(keys::KeysMsg),
    /// Cache geöffnet (oder nicht).
    StoreReady(Result<Arc<Store>, String>),
    FoldersLoaded(AccountId, Result<Vec<Folder>, String>),
    /// Zugang (Passwort, OAuth2-Token, Client-Zertifikat) für die Engine geladen (M13).
    AccessLoaded(
        AccountId,
        Result<crate::access::Access, crate::access::Missing>,
    ),
    /// Meldung einer Sync-Engine.
    Sync(AccountId, SyncUpdate),
    /// Ordner oder gemeinsame Ansicht in der Ordnerleiste gewählt.
    SelectSource(Source),
    /// Ordner einer Ansicht sofort abgleichen und Wartendes senden („Senden und empfangen“).
    Refresh(Source),
    /// Dasselbe für alle Ordner eines Kontos.
    RefreshAccount(AccountId),
    /// Konto in der Ordnerleiste auf- oder zuklappen.
    ToggleAccount(AccountId),
    /// Ordner mit Unterordnern (Name am Server) auf- oder zuklappen.
    ToggleFolder(AccountId, String),
    ListLoaded(u64, Result<ListPage, String>),
    RowsLoaded(u64, Result<reader::Rows, String>),
    ListScrolled(scrollable::Viewport),
    SetSort(SortKey),
    ToggleReverse,
    ToggleFilter(Filter),
    ClearFilters,
    SelectMessage(i64),
    /// Mail im eigenen Fenster öffnen (Doppelklick, Enter).
    OpenWindow(i64),
    MailLoaded(Pane, i64, Result<Fetched, String>),
    Reader(Pane, ReaderMsg),
    /// HTML-Fassung einer Mail (Layout, Kacheln, externe Inhalte).
    Html(Pane, HtmlMsg),
    /// Konversationen (auf-/zuklappen, Verlauf, Einstellungen).
    Thread(ThreadMsg),
    /// Suche (M09).
    Search(SearchMsg),
    /// Sonderordner-Rollen, gemeinsame Ansicht, Kontextmenü eines Kontos.
    Roles(RoleMsg),
    /// Skalierung des Bildschirms (beim Öffnen und bei Änderung).
    ScaleFactor(f32),
    /// Link aus einer Mail im Browser öffnen.
    OpenLink(String),
    /// Anhang bzw. Rohmail nach `path` schreiben (nach dem Dateidialog; Tests direkt).
    WriteFiles(Pane, Arc<Loaded>, SaveWhat, PathBuf),
    FilesWritten(Pane, Result<String, String>),
    /// Gelesen-Status der ausgewählten Mail umschalten.
    ToggleSeen,
    /// Verzögerung für „als gelesen markieren“ abgelaufen.
    MarkReadDue(Pane, i64),
    /// Gelesen-Status im Cache geschrieben; dazu der Ladezähler der Liste beim Ändern.
    FlagsWritten(AccountId, u64, Result<(), String>),
    MarkReadSelected(MarkRead),
    MonospaceSelected(bool),
    /// Einstellungen → Lesen → Bevorzugte Fassung.
    PreferSelected(franko_core::settings::Preferred),
    /// Einstellungen → Lesen → Externe Inhalte (global).
    ExternalSelected(franko_core::external::ExternalContent),
    /// Freigabe (Absender oder Domain) entfernen.
    ApprovalRemoved(String),
    SettingsPage(ui::settings_window::Page),
    /// Taste in einem Fenster (nicht von einem Widget verbraucht).
    Key(window::Id, Key, Modifiers),
    /// Umschalttasten geändert (Strg/Shift-Klick, Kopieren beim Ablegen).
    Modifiers(Modifiers),
    /// Fenstergröße geändert.
    Resized(window::Id, Size),
    /// Fenster verschoben (nicht unter Wayland).
    Moved(window::Id, iced::Point),
    /// Das Hauptfenster steht seit einem Moment still: Größe und Lage speichern.
    GeometrySettled(u64),
    /// Größe des Bildschirms, auf dem das Hauptfenster aufgegangen ist.
    ScreenSize(window::Id, Option<Size>),
    /// Trennlinie neben Ordnerleiste oder Liste gezogen (neue Breite in px).
    PaneWidth(ui::resizable::PaneEdge, f32),
    /// Trennlinie losgelassen: Breite speichern.
    PaneWidthDone,
    /// Layout-Varianten und Spaltenköpfe (M14).
    Layout(LayoutMsg),
    /// Aktionen (M08): Leiste, Tastatur, Kontextmenüs, Drag & Drop, Rückgängig.
    Action(ActionMsg),
    /// Zeile einer angezeigten Mail neu gelesen (Flags nach einer Aktion).
    SummaryRefreshed(Pane, Box<MessageSummary>),
    /// Erstes gezeichnetes Bild (für die Startzeit-Messung).
    Frame,
    /// Verfassen (M10).
    Compose(window::Id, ComposeMsg),
    NewMail,
    /// Antworten, Allen antworten, Weiterleiten (auf die angezeigte Mail).
    Respond(crate::compose::Kind, Pane),
    /// Mail für Antworten/Weiterleiten aus dem Cache gelesen (Auswahl ohne Vorschau).
    RespondFetched(crate::compose::Kind, Result<Fetched, String>),
    /// Mail der Rolle Entwürfe gelesen (Doppelklick: weiter schreiben).
    DraftFetched(i64, Result<Fetched, String>),
    /// Entwürfe, deren Fenster beim letzten Mal offen blieben (Absturz).
    DraftsRestored(Result<Vec<outbox::Taken>, String>),
    KnownLoaded(Result<Vec<franko_store::KnownAddress>, String>),
    /// Neue Aufträge in der Warteschlange eines Kontos (Engine anstoßen).
    QueueChanged(AccountId),
    Outbox(OutboxMsg),
    /// Fenster soll schließen (Verfassen fragt nach).
    CloseRequested(window::Id),
    /// Datei auf ein Fenster gezogen.
    FileDropped(window::Id, PathBuf),
    /// Rücktaste (auch von einem Feld verbraucht): löscht in Adressfeldern den letzten Chip.
    Backspace(window::Id, bool, Modifiers),
    /// Einstellungen → Schreiben → Senden verzögern (Sekunden).
    SendDelaySelected(u32),
    /// Einstellungen → Konten: Kopie in Gesendet ablegen.
    SaveSentCopy(AccountId, bool),
    /// Einstellungen → Konten: Editor-Modus neuer Mails einer Identität.
    IdentityEditor(AccountId, usize, franko_core::account::EditorMode),
    /// Einstellungen → Konten: Kontofarbe (Index in `color.accounts`).
    AccountColor(AccountId, usize),
    /// Eigene Fensterleiste (ADR 0014).
    Window(window::Id, ui::window_bar::WindowCmd),
    WindowMaximized(window::Id, bool),
    /// Einstellungen → Darstellung: Fensterleiste des Systems.
    SystemTitlebar(bool),
    /// Kontakte (ADR 0015).
    Contacts(contacts::ContactsMsg),
    /// Einstellungen → Signaturen (M11).
    Signatures(signatures::SignatureMsg),
    /// Rechtschreibprüfung (M11).
    Spell(spell::SpellMsg),
    /// Einstellungen → Konten → Identitäten (M11).
    Identity(identities::IdentityMsg),
    /// Markierten Text in die Zwischenablage (Strg+C, „Kopieren“; B11).
    Copy(String),
    /// Fertige Auswahl: unter Linux in die Primärauswahl (Einfügen mit der mittleren Maustaste).
    CopyPrimary(String),
    /// Menü „Kopieren“ über einer Auswahl öffnen bzw. schließen.
    TextMenu(Option<ui::mail_view::TextMenu>),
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
    /// Sprache des Systems (`de-DE`, `en_US.UTF-8` …) für die Einstellung „Wie das System“;
    /// `FRANKO_LANG` überschreibt sie (Screenshots).
    pub locale: Option<String>,
}

/// Der Anwendungszustand.
pub struct Franko {
    /// Tokens in der gewählten Dichte (siehe [`Tokens::with_density`]).
    tokens: Tokens,
    /// Tokens, wie sie geladen wurden.
    base_tokens: Tokens,
    /// Sprache des Systems (siehe [`BootConfig::locale`]).
    locale: Option<String>,
    palettes: Palettes,
    themes: (Theme, Theme),
    pub settings: Settings,
    settings_path: Option<PathBuf>,
    pub system_mode: Option<Mode>,
    windows: BTreeMap<window::Id, WindowKind>,
    /// Fenster, die Franko geöffnet hat, deren Öffnen aber noch nicht gemeldet ist. Ihre Art
    /// steht schon fest: Sie zeichnen von Anfang an ihren eigenen Inhalt (sonst bekäme ein neues
    /// Fenster in den ersten Bildern die Hauptansicht, deren HTML-Vorschau dann Breite und
    /// sichtbare Kacheln der echten Vorschau überschreibt).
    opening: BTreeMap<window::Id, WindowKind>,
    /// Maximierte Fenster (Symbol des Maximieren-Knopfs).
    maximized: BTreeSet<window::Id>,
    pub contacts: contacts::Contacts,
    pub signature_editor: signatures::SignatureEditor,
    /// Bilder formatierter Signaturen (Datei → Daten), siehe [`signatures::load_images`].
    pub signature_images: HashMap<String, Arc<Vec<u8>>>,
    pub spell: spell::Spell,
    identity_removed: Option<(AccountId, usize, franko_core::account::Identity)>,
    started: Instant,
    first_frame_seen: bool,
    startup_probe: bool,
    secrets: Option<Arc<dyn SecretStore>>,
    /// Schlüsselablage für S/MIME und OpenPGP (M12), sobald geöffnet.
    crypto: Option<crate::crypto::Crypto>,
    /// Beim Start nach neuen Versionen fragen dürfen (nur das echte Programm, nie Tests).
    update_check: bool,
    /// Neuere Version gefunden (Hinweis in der Statusleiste, bis er weggeklickt wird).
    pub update: Option<crate::updates::Release>,
    /// Als deb oder rpm installiert (`updates::from_package_manager`).
    packaged: bool,
    /// Läuft als Flatpak (`desktop::in_flatpak`): Updates kommen von dort.
    pub flatpak: bool,
    /// Offene Fenster lassen sich nur durch Neu-Öffnen nach vorn holen (Wayland,
    /// `window_bar::reopen_to_raise`).
    reopen_to_raise: bool,
    /// Erster Start ohne Konto: Den Assistenten öffnen, sobald das Hauptfenster steht.
    welcome: bool,
    /// Einstellungsseite „Schlüssel & Zertifikate“.
    pub keys: keys::KeysPage,
    /// Regelmäßiges Aktualisieren fremder Schlüssel: höchstens ein Abruf gleichzeitig.
    pub key_refresher: franko_core::keyrefresh::Refresher,
    /// Hinweis in der Ordnerleiste, wenn kein Schlüsselbund verfügbar ist (deutsch, übersetzt
    /// beim Zeichnen).
    secrets_note: Option<&'static str>,
    pub wizard: Option<Wizard>,
    pub passwords: Option<PasswordPrompt>,
    cache: CacheLocation,
    store: Option<Arc<Store>>,
    /// Schreibt Aktionen in den Cache, in der Reihenfolge, in der sie ausgelöst werden.
    writer: engines::Writer,
    /// Fehler, wenn der Cache nicht geöffnet werden konnte (Hinweis in der Ordnerleiste).
    cache_error: Option<String>,
    engines: BTreeMap<AccountId, EngineHandle>,
    /// Konten, deren Engine gerade startet (Passwort wird gelesen).
    starting: BTreeSet<AccountId>,
    pub sync_status: BTreeMap<AccountId, SyncStatus>,
    /// Was die Engine eines Kontos gerade tut (Statusleiste).
    pub activity: BTreeMap<AccountId, Activity>,
    /// Uhrzeit des letzten fertigen Abgleichs („Stand 15:49“).
    last_synced: Option<String>,
    /// Ordner je Konto, wie zuletzt aus dem Cache gelesen.
    pub folders: BTreeMap<AccountId, Vec<Folder>>,
    folders_loading: BTreeSet<AccountId>,
    folders_stale: BTreeSet<AccountId>,
    /// Ordner → Index des Kontos in `settings.accounts`.
    folder_account: HashMap<FolderId, usize>,
    /// Ordner → Anzeigename (Etikett in Rollen mit mehreren Quellen).
    folder_names: HashMap<FolderId, String>,
    /// Sonderordner-Rollen je Konto (aus Ordnerliste und Einstellungen).
    pub roles: HashMap<AccountId, folders::AccountRoles>,
    /// Fähigkeiten der Server (nach der Anmeldung gemeldet).
    pub features: HashMap<AccountId, franko_imap::sync::Features>,
    /// Offenes Kontextmenü eines Kontos (Index).
    pub account_menu: Option<usize>,
    /// Formular „Weiteren Ordner zuordnen“.
    pub assign: AssignForm,
    pub list: ListState,
    pub preview: Option<Reader>,
    /// Verlauf einer Konversation in der Vorschau (statt `preview`).
    pub conversation: Option<reader::Conversation>,
    /// Offenes Kontextmenü einer Ansicht in der Ordnerleiste.
    pub folder_menu: Option<Source>,
    pub mail_windows: BTreeMap<window::Id, MailWindow>,
    pub focus: Area,
    pub settings_page: ui::settings_window::Page,
    /// Feste Uhrzeit für Tests und Screenshots; sonst die Systemzeit.
    clock: Option<ZonedDateTime>,
    /// Render-Thread für HTML-Mails.
    html: franko_html::Renderer,
    /// HTTP-Client für externe Inhalte (ohne Cookies, Referrer, User-Agent).
    fetcher: Option<franko_net::http::Fetcher>,
    /// Skalierung des Hauptfensters (Gerätepixel je logischem Pixel).
    scale: f32,
    /// Breite der HTML-Ansicht je Anzeige, wie das Widget sie gemeldet hat.
    html_width: HashMap<Pane, f32>,
    /// Rückgängig-Stapel (M08).
    pub undo: UndoStack<crate::actions::Op>,
    /// Hinweisleiste unten.
    pub toast: Option<Toast>,
    toast_serial: u64,
    /// Offene Rückfrage (endgültig löschen, zwischen Konten verschieben).
    pub confirm: Option<Confirm>,
    /// Tastenbelegung aus den Einstellungen.
    pub keymap: Keymap,
    /// Gedrückte Umschalttasten.
    modifiers: Modifiers,
    /// Offenes Kontextmenü einer Zeile der Liste.
    pub row_menu: Option<i64>,
    /// Offenes Menü „Kopieren“ über markiertem Text (B11).
    pub text_menu: Option<ui::mail_view::TextMenu>,
    /// Breite des Hauptfensters (Überlauf der Aktionsleiste).
    pub main_width: f32,
    /// Höhe des Hauptfensters (Höhe der Liste „untereinander“).
    pub main_height: f32,
    /// Letzte gemeldete Lage und Speicherstand des Hauptfensters.
    geometry: geometry::Geometry,
    /// Spaltenkopf, der gerade gezogen wird (einzeilige Liste).
    column_drag: Option<franko_core::layout::Column>,
    /// Kontextmenü der Spaltenköpfe offen.
    column_menu: bool,
    /// Formular „Neuer Unterordner“ bzw. „Umbenennen“.
    pub folder_form: Option<FolderForm>,
    /// „…“-Menü der Aktionsleiste offen.
    pub overflow: bool,
    pub drag: crate::drag::Drag,
    /// Übertragungen in ein anderes Konto, die auf den Inhalt warten.
    waiting: Vec<(crate::actions::Op, FolderId, u32)>,
    /// Einstellungen → Aktionsleiste: aufgeklappter Knopf und Icon-Suche.
    pub toolbar_open: Option<usize>,
    pub icon_search: String,
    /// Suche (M09).
    pub search: SearchState,
    /// Die Indexierung läuft; `index_again`: danach noch einmal (neue Inhalte).
    pub indexing: bool,
    index_again: bool,
    /// Verfassen-Fenster (M10).
    pub composers: BTreeMap<window::Id, Composer>,
    /// Entwurf, dessen Inhalt für „weiter schreiben“ vom Server kommt (Mail, Ordner, UID).
    pending_draft: Option<(i64, FolderId, u32)>,
    /// Bekannte Adressen für Vorschläge (aus dem Cache).
    pub known: Arc<Vec<franko_store::KnownAddress>>,
    known_at: Option<i64>,
    /// `SIZE`-Limit des Postausgangs je Konto (nach Abfrage).
    pub smtp_limits: HashMap<AccountId, u64>,
    limit_probed: BTreeSet<AccountId>,
    /// Inhalt des Postausgangs (M10).
    pub outbox: Vec<franko_store::OutboxSummary>,
    /// Konten, deren Postausgang gerade bearbeitet wird.
    outbox_busy: BTreeSet<AccountId>,
    /// Reihenfolge der lokalen Entwurfs-Schreibvorgänge.
    draft_writes: compose::DraftWrites,
    /// Desktop-Integration (Infobereich, Benachrichtigungen): nur in der echten App, nicht in
    /// Tests und bei der Startzeit-Messung.
    desktop: bool,
    /// Mit diesem `mailto:`-Link gestartet; das Fenster öffnet, sobald der Cache da ist.
    mailto: Option<Mailto>,
    tray: Option<crate::desktop::Tray>,
    /// Meldet das System einen Infobereich? (Linux: StatusNotifierWatcher)
    tray_available: bool,
    /// Hauptfenster in den Infobereich minimiert.
    main_hidden: bool,
    /// Wasserlinien für Benachrichtigungen je Posteingang.
    notify_marks: franko_core::notify::Watermarks<FolderId>,
    /// Gezeigte Benachrichtigungen dieser Sitzung (zuletzt höchstens 50).
    pub notices: Vec<Shown>,
    /// Zuletzt vergebene Kennung einer Benachrichtigung.
    notice_key: u64,
    /// Befehl, dessen Kürzel gerade aufgenommen wird (Einstellungen → Tastenkürzel).
    capture: Option<franko_core::keys::Command>,
    /// Konten, deren Cache gerade geleert wird.
    clearing: Vec<AccountId>,
    /// Konto, dessen Entfernen in der Kontoseite bestätigt werden soll (M13).
    removing: Option<AccountId>,
    /// Konto, dessen Name gerade geändert wird, und der Entwurf (F6).
    rename: Option<(AccountId, String)>,
    /// Was nach dem Anhalten einer Engine geschieht.
    after_stop: HashMap<AccountId, AfterStop>,
    /// Speicherorte (Einstellungen → Erweitert).
    locations: Vec<(&'static str, PathBuf)>,
    /// Fenster „Über Franko“.
    pub about: AboutState,
    /// Geplanter nächster Versuch.
    outbox_wake: Option<i64>,
    /// Die Liste zeigt den Postausgang.
    pub show_outbox: bool,
}

/// Hinweis im Assistenten, solange der Schlüsselbund noch geöffnet wird.
const KEYRING_BUSY: &str =
    "Der Schlüsselbund wird noch geöffnet – bitte versuche es gleich noch einmal.";

impl Franko {
    /// Zustand ohne Fenster (für Tests und als Grundlage von [`Franko::boot`]).
    pub fn new(config: BootConfig) -> Result<Self, crate::theme::TokenError> {
        let palettes = Palettes::from_tokens(&config.tokens)?;
        let themes = (palettes.light.iced_theme(), palettes.dark.iced_theme());
        let settings_keys = config.settings.keys.clone();
        // Infobereich und Benachrichtigungen nur im echten Programm (`with_desktop`): Tests mit
        // Cache auf der Platte dürfen kein Symbol anlegen (unter macOS nur im Haupt-Thread).
        let desktop = false;
        let locations = system::locations(config.settings_path.as_deref(), &config.cache);
        let signature_images =
            signatures::load_images(config.settings_path.as_deref(), &config.settings.signatures);
        franko_core::i18n::set(
            config
                .settings
                .appearance
                .language
                .resolve(config.locale.as_deref()),
        );
        let main_size = geometry::window_settings(config.settings.window).size;
        Ok(Self {
            tokens: config
                .tokens
                .with_density(config.settings.appearance.density),
            base_tokens: config.tokens,
            palettes,
            themes,
            settings: config.settings,
            settings_path: config.settings_path,
            system_mode: None,
            windows: BTreeMap::new(),
            opening: BTreeMap::new(),
            maximized: BTreeSet::new(),
            contacts: contacts::Contacts::load(&config.cache),
            signature_editor: signatures::SignatureEditor::default(),
            signature_images,
            spell: spell::Spell::load(&config.cache),
            identity_removed: None,
            started: config.started,
            first_frame_seen: false,
            startup_probe: config.startup_probe,
            locale: config.locale,
            secrets: config.secrets,
            crypto: None,
            update_check: false,
            update: None,
            packaged: false,
            flatpak: false,
            reopen_to_raise: false,
            welcome: false,
            keys: keys::KeysPage::default(),
            key_refresher: franko_core::keyrefresh::Refresher::default(),
            secrets_note: None,
            wizard: None,
            passwords: None,
            cache: config.cache,
            store: None,
            writer: engines::Writer::new(),
            cache_error: None,
            engines: BTreeMap::new(),
            starting: BTreeSet::new(),
            sync_status: BTreeMap::new(),
            activity: BTreeMap::new(),
            last_synced: None,
            folders: BTreeMap::new(),
            folders_loading: BTreeSet::new(),
            folders_stale: BTreeSet::new(),
            folder_account: HashMap::new(),
            folder_names: HashMap::new(),
            roles: HashMap::new(),
            features: HashMap::new(),
            account_menu: None,
            assign: AssignForm::default(),
            list: ListState::default(),
            preview: None,
            conversation: None,
            folder_menu: None,
            mail_windows: BTreeMap::new(),
            focus: Area::default(),
            settings_page: ui::settings_window::Page::default(),
            clock: None,
            html: franko_html::Renderer::spawn(franko_html::BlitzEngine::with_system_fonts),
            fetcher: franko_net::http::Fetcher::new(Duration::from_secs(20))
                .inspect_err(|e| tracing::warn!(error = %e, "HTTP-Client nicht verfügbar"))
                .ok(),
            scale: 1.0,
            html_width: HashMap::new(),
            undo: UndoStack::default(),
            toast: None,
            toast_serial: 0,
            confirm: None,
            keymap: Keymap::new(&settings_keys),
            modifiers: Modifiers::empty(),
            row_menu: None,
            text_menu: None,
            main_width: main_size.width,
            main_height: main_size.height,
            geometry: geometry::Geometry::default(),
            column_drag: None,
            column_menu: false,
            folder_form: None,
            overflow: false,
            drag: crate::drag::Drag::default(),
            waiting: Vec::new(),
            toolbar_open: None,
            icon_search: String::new(),
            search: SearchState::default(),
            indexing: false,
            index_again: false,
            composers: BTreeMap::new(),
            pending_draft: None,
            known: Arc::new(Vec::new()),
            known_at: None,
            smtp_limits: HashMap::new(),
            limit_probed: BTreeSet::new(),
            outbox: Vec::new(),
            outbox_busy: BTreeSet::new(),
            draft_writes: compose::DraftWrites::default(),
            desktop,
            mailto: None,
            tray: None,
            tray_available: true,
            main_hidden: false,
            notify_marks: franko_core::notify::Watermarks::default(),
            notices: Vec::new(),
            notice_key: 0,
            capture: None,
            clearing: Vec::new(),
            removing: None,
            rename: None,
            after_stop: HashMap::new(),
            locations,
            about: AboutState::default(),
            outbox_wake: None,
            show_outbox: false,
        })
    }

    /// Start: Hauptfenster öffnen, Farbschema des Systems abfragen, Schlüsselbund öffnen; ohne
    /// Konto danach den Assistenten „Konto hinzufügen“ (nach dem ersten Bild des Hauptfensters:
    /// Gingen beide zugleich auf, läge das Hauptfenster je nach Reihenfolge darüber).
    pub fn boot(mut self) -> (Self, Task<Message>) {
        self.list.source = self.home_source();
        let main = geometry::window_settings(self.settings.window);
        let maximized = main.maximized;
        let (id, open) = self.open_window(main, WindowKind::Main);
        if maximized {
            self.maximized.insert(id);
            self.geometry.maximize = true;
        }
        let mut tasks = vec![
            iced::system::theme().map(Message::SystemTheme),
            open,
            self.load_system_contacts(),
            self.spell_boot(),
        ];
        if self.secrets.is_none() {
            tasks.push(Task::perform(open_secrets(), Message::SecretsReady));
        }
        if self.crypto.is_none()
            && let CacheLocation::Disk { data, .. } = &self.cache
        {
            let dir = data.join("keys");
            tasks.push(Task::perform(
                engines::blocking(move || crate::crypto::Crypto::open(dir)),
                Message::CryptoReady,
            ));
        }
        if !matches!(self.cache, CacheLocation::Off) {
            tasks.push(Task::perform(
                engines::open_store(self.cache.clone()),
                Message::StoreReady,
            ));
        }
        self.welcome = self.settings.accounts.is_empty() && !self.startup_probe;
        if self.update_check
            && !self.flatpak
            && self.settings.general.check_updates
            && !self.startup_probe
        {
            tasks.push(Task::perform(
                crate::updates::check(env!("CARGO_PKG_VERSION")),
                Message::UpdateChecked,
            ));
        }
        (self, Task::batch(tasks))
    }

    /// Feste Uhrzeit (Tests, Screenshots).
    pub fn set_clock(&mut self, now: ZonedDateTime) {
        self.clock = Some(now);
    }

    fn now(&self) -> ZonedDateTime {
        self.clock.clone().unwrap_or_else(crate::dates::now)
    }

    /// Der Cache, sobald er offen ist.
    pub fn store(&self) -> Option<&Arc<Store>> {
        self.store.as_ref()
    }

    /// Passwortspeicher, sobald er offen ist.
    pub fn secrets(&self) -> Option<&Arc<dyn SecretStore>> {
        self.secrets.as_ref()
    }

    /// Schlüsselablage vorgeben (Tests; sonst öffnet `boot` sie im Datenverzeichnis).
    /// Update-Prüfung beim Start erlauben (nur `lib::run`; Tests fragen nie im Netz).
    pub fn with_update_check(mut self, on: bool) -> Self {
        self.update_check = on;
        self
    }

    /// Franko kam als deb oder rpm: Der Hinweis auf neue Versionen nennt die Paketverwaltung.
    pub fn with_package_manager(mut self, on: bool) -> Self {
        self.packaged = on;
        self
    }

    /// Franko läuft als Flatpak: keine eigene Update-Prüfung, die Einstellungen sagen, warum.
    pub fn with_flatpak(mut self, on: bool) -> Self {
        self.flatpak = on;
        self
    }

    /// Offene Fenster zum Nach-vorne-Holen neu öffnen (`window_bar::reopen_to_raise`).
    pub fn with_reopen_to_raise(mut self, on: bool) -> Self {
        self.reopen_to_raise = on;
        self
    }

    /// Symbol im Infobereich und Benachrichtigungen des Systems (nur `lib::run`, nicht beim
    /// Messen der Startzeit und nicht in Tests).
    pub fn with_desktop(mut self, on: bool) -> Self {
        self.desktop = on && !self.startup_probe;
        self
    }

    /// Öffnet nach dem Start eine neue Mail mit den Angaben aus einem `mailto:`-Link.
    pub fn with_mailto(mut self, url: Option<&str>) -> Self {
        self.mailto = url.and_then(Mailto::parse);
        self
    }

    pub fn with_crypto(mut self, crypto: crate::crypto::Crypto) -> Self {
        self.crypto = Some(crypto);
        self
    }

    /// Schlüsselablage, sobald sie offen ist.
    pub fn crypto(&self) -> Option<&crate::crypto::Crypto> {
        self.crypto.as_ref()
    }

    /// Was ein Hintergrund-Task zum Öffnen signierter und verschlüsselter Mails braucht.
    pub(crate) fn opener(&self) -> Option<crate::crypto::Opener> {
        self.crypto.clone().map(|crypto| crate::crypto::Opener {
            crypto,
            secrets: self.secrets.clone(),
            offers: self.settings.crypto.key_offers,
            own_addresses: self
                .settings
                .accounts
                .iter()
                .flat_map(|a| a.identities.iter())
                .map(|i| i.address.trim().to_ascii_lowercase())
                .collect(),
        })
    }

    /// Fenster vergessen (beim Schließen); liefert seine Art.
    fn forget_window(&mut self, id: window::Id) -> Option<WindowKind> {
        self.maximized.remove(&id);
        let opening = self.opening.remove(&id);
        self.windows.remove(&id).or(opening)
    }

    /// Öffnet ein Fenster der Art `kind` und merkt sich die Art sofort (siehe `opening`).
    pub(crate) fn open_window(
        &mut self,
        settings: window::Settings,
        kind: WindowKind,
    ) -> (window::Id, Task<Message>) {
        let (id, open) = window::open(self.decorate(settings));
        self.opening.insert(id, kind);
        (id, open.map(move |id| Message::WindowOpened(id, kind)))
    }

    /// Holt das offene Fenster der Art `kind` nach vorn; `None`, wenn es keins gibt. Unter
    /// Wayland geht das nur, indem Franko es schließt und neu öffnet; der Inhalt steht in
    /// `self` und bleibt.
    pub(crate) fn raise_window(
        &mut self,
        kind: WindowKind,
        settings: window::Settings,
    ) -> Option<Task<Message>> {
        // Geht gerade erst auf und landet damit ohnehin vorn.
        if self.opening_window(kind).is_some() {
            return Some(Task::none());
        }
        let id = self.window_of(kind)?;
        if !self.reopen_to_raise {
            return Some(window::gain_focus(id));
        }
        let (_, open) = self.open_window(settings, kind);
        Some(window::close::<Message>(id).chain(open))
    }

    /// Art eines Fensters, auch wenn sein Öffnen noch nicht gemeldet ist.
    pub fn window_kind(&self, id: window::Id) -> Option<WindowKind> {
        self.windows
            .get(&id)
            .or_else(|| self.opening.get(&id))
            .copied()
    }

    /// Ein Fenster der Art `kind`, dessen Öffnen noch nicht gemeldet ist.
    pub fn opening_window(&self, kind: WindowKind) -> Option<window::Id> {
        self.opening
            .iter()
            .find(|(_, k)| **k == kind)
            .map(|(id, _)| *id)
    }

    /// Fenster-Einstellungen mit eigener oder System-Leiste (ADR 0014).
    pub(crate) fn decorate(&self, settings: window::Settings) -> window::Settings {
        let mut settings =
            ui::window_bar::apply(settings, self.settings.appearance.system_titlebar);
        // Fenstersymbol (X11, Windows; Wayland nimmt es über die App-ID aus der .desktop-Datei).
        settings.icon =
            crate::desktop::icon::render(crate::desktop::ICON_SIZE, self.icon_colors(), 0)
                .and_then(|i| window::icon::from_rgba(i.data, i.width, i.height).ok());
        #[cfg(target_os = "linux")]
        {
            settings.platform_specific.application_id = crate::desktop::app_id().to_owned();
        }
        settings
    }

    /// Eigene Leiste für ein Fenster, wenn sie an ist.
    pub(crate) fn chrome(&self, window: window::Id) -> Option<ui::window_bar::Chrome> {
        (!self.settings.appearance.system_titlebar).then(|| ui::window_bar::Chrome {
            window,
            maximized: self.maximized.contains(&window),
        })
    }

    /// Breiten von Ordnerleiste und Liste im Hauptfenster (gezogen oder Vorgabe, in den Grenzen).
    pub fn pane_widths(&self) -> (f32, f32) {
        let a = &self.settings.appearance;
        ui::resizable::widths(
            self.main_width,
            a.folder_width,
            a.list_width,
            (self.tokens.size.sidebar_width, self.tokens.size.list_width),
            a.folder_pane.visible(),
        )
    }

    /// Farbe des Fensterrahmens (mit ihm die Ränder zum Größeziehen): nur, wenn Franko die
    /// Leiste zeichnet und das Fenster nicht maximiert ist; unter macOS zeichnet das System ihn.
    pub fn window_frame(&self, window: window::Id) -> Option<iced::Color> {
        self.chrome(window)
            .filter(|c| !c.maximized && !ui::window_bar::SYSTEM_BUTTONS)
            .map(|_| self.ui().p.window_frame)
    }

    fn window_bar_command(
        &mut self,
        id: window::Id,
        cmd: ui::window_bar::WindowCmd,
    ) -> Task<Message> {
        use ui::window_bar::WindowCmd;
        match cmd {
            WindowCmd::Drag => window::drag(id),
            WindowCmd::Minimize => window::minimize(id, true),
            WindowCmd::ToggleMaximize => {
                // Symbol sofort umstellen; die Größenänderung bestätigt es.
                if !self.maximized.remove(&id) {
                    self.maximized.insert(id);
                }
                window::toggle_maximize(id)
            }
            // Wie der Schließen-Knopf des Systems: Verfassen fragt nach.
            WindowCmd::Close => {
                if self.composers.contains_key(&id) {
                    self.compose_update(id, ComposeMsg::CloseRequested)
                } else if self.windows.get(&id) == Some(&WindowKind::Main) {
                    self.close_main(id)
                } else {
                    window::close(id)
                }
            }
            WindowCmd::Resize(direction) => window::drag_resize(id, direction),
            WindowCmd::Menu => window::show_system_menu(id),
        }
    }

    fn window_of(&self, kind: WindowKind) -> Option<window::Id> {
        self.windows
            .iter()
            .find(|(_, k)| **k == kind)
            .map(|(id, _)| *id)
    }

    fn open_account_wizard(&mut self) -> Task<Message> {
        // Vor dem Nach-vorne-Holen: Gleich nach „Abbrechen“ ist das Fenster noch da, sein
        // Inhalt aber schon weg.
        if self.wizard.is_none() {
            self.wizard = Some(Wizard::new());
        }
        self.raise_window(WindowKind::AccountWizard, account_window_settings())
            .unwrap_or_else(|| self.open_wizard_window())
    }

    fn open_wizard_window(&mut self) -> Task<Message> {
        self.open_window(account_window_settings(), WindowKind::AccountWizard)
            .1
    }

    /// Ordner für geschützte Kopien von Client-Zertifikaten (im Datenverzeichnis).
    pub(crate) fn cert_dir(&self) -> Option<std::path::PathBuf> {
        match &self.cache {
            CacheLocation::Disk { data, .. } => Some(data.clone()),
            CacheLocation::Memory | CacheLocation::Off => None,
        }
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
                self.opening.remove(&id);
                self.windows.insert(id, kind);
                if kind == WindowKind::Main {
                    self.start_tray();
                    Task::batch([
                        window::scale_factor(id).map(Message::ScaleFactor),
                        window::monitor_size(id).map(move |s| Message::ScreenSize(id, s)),
                        self.maximize_again(id),
                    ])
                } else {
                    Task::none()
                }
            }
            Message::WindowClosed(id) => match self.forget_window(id) {
                // Das Hauptfenster schließen beendet Franko.
                Some(WindowKind::Main) => {
                    self.save_geometry();
                    iced::exit()
                }
                // Zum Nach-vorne-Holen neu geöffnet: Der Inhalt gehört jetzt dem neuen Fenster.
                Some(kind @ (WindowKind::AccountWizard | WindowKind::Passwords))
                    if self.opening_window(kind).or(self.window_of(kind)).is_some() =>
                {
                    Task::none()
                }
                Some(WindowKind::AccountWizard) => {
                    self.wizard = None;
                    Task::none()
                }
                Some(WindowKind::Passwords) => {
                    self.passwords = None;
                    Task::none()
                }
                Some(WindowKind::Mail) => {
                    self.mail_windows.remove(&id);
                    self.html_width.remove(&Pane::Window(id));
                    Task::none()
                }
                _ => {
                    // Verfassen ohne Rückfrage zu (System): lokaler Entwurf bleibt.
                    self.composers.remove(&id);
                    Task::none()
                }
            },
            Message::SecretsReady(ready) => self.secrets_ready(ready),
            Message::CryptoReady(result) => self.crypto_ready(result),
            Message::UpdateChecked(release) => {
                if self.settings.general.check_updates {
                    if let Some(r) = &release {
                        tracing::info!(version = %r.version, "Neue Version erschienen");
                    }
                    self.update = release;
                }
                Task::none()
            }
            Message::OpenUpdate => match self.update.as_ref() {
                Some(r) => {
                    let url = r.url.clone();
                    self.update(Message::OpenLink(url))
                }
                None => Task::none(),
            },
            Message::DismissUpdate => {
                self.update = None;
                Task::none()
            }
            Message::Keys(msg) => self.keys_update(msg),
            Message::KeyRefresh => {
                let Some(crypto) = self.crypto.clone() else {
                    return Task::none();
                };
                if !self.settings.crypto.refresh || self.key_refresher.running().is_some() {
                    return Task::none();
                }
                Task::perform(
                    crate::sync::blocking(move || Ok(crypto.refresh_candidates())),
                    |r| Message::KeyRefreshPlan(r.unwrap_or_default()),
                )
            }
            Message::KeyRefreshPlan(candidates) => {
                let Some(crypto) = self.crypto.clone() else {
                    return Task::none();
                };
                let Some(next) = self.key_refresher.start(&candidates, unix_now()) else {
                    return Task::none();
                };
                let dirs = self.settings.crypto.directories_in_order();
                Task::perform(
                    async move {
                        let fpr = next.fingerprint.clone();
                        crypto.refresh(next, dirs).await;
                        fpr
                    },
                    Message::KeyRefreshed,
                )
            }
            Message::KeyRefreshed(fpr) => {
                self.key_refresher.finish(&fpr);
                self.contacts_sync_keys();
                Task::none()
            }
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
                tasks.push(self.start_indexing());
                tasks.push(self.restore_composers());
                if let Some(mail) = self.mailto.take() {
                    tasks.push(self.mail_to(&mail));
                }
                Task::batch(tasks)
            }
            Message::StoreReady(Err(e)) => {
                tracing::error!(error = %e, "Cache nicht geöffnet");
                self.cache_error = Some(e.to_string());
                Task::none()
            }
            Message::FoldersLoaded(account, result) => {
                self.folders_loading.remove(&account);
                match result {
                    Ok(folders) => {
                        self.folders.insert(account.clone(), folders);
                        self.index_folders();
                        self.refresh_tray();
                    }
                    Err(e) => tracing::error!(error = %e, "Ordner nicht gelesen"),
                }
                let mut tasks = vec![self.check_open_notices()];
                // Die Ansicht umfasst andere Ordner als zuletzt geladen (neues Konto, erster
                // Abgleich): neu laden.
                let own = if self.threads_on(self.list.source) {
                    self.own_reply_folders(self.list.source)
                } else {
                    Vec::new()
                };
                if self.source_folders(self.list.source) != self.list.folders
                    || own != self.list.own
                    || !self.list.loaded
                {
                    tasks.push(self.reload_list(false));
                }
                if self.folders_stale.remove(&account) {
                    tasks.push(self.load_folders(account));
                }
                Task::batch(tasks)
            }
            Message::AccessLoaded(account, result) => self.access_loaded(account, result),
            Message::Sync(account, update) => self.sync_update(account, update),
            Message::OpenSettings => {
                // Die gewählte Seite steht in `settings_page` und bleibt.
                if let Some(raise) =
                    self.raise_window(WindowKind::Settings, settings_window_settings())
                {
                    return raise;
                }
                self.open_window(settings_window_settings(), WindowKind::Settings)
                    .1
            }
            Message::PaneWidth(edge, width) => {
                use ui::resizable::PaneEdge;
                let wanted = Some(width.round().max(0.0) as u32);
                match edge {
                    PaneEdge::Folders => self.settings.appearance.folder_width = wanted,
                    PaneEdge::List => self.settings.appearance.list_width = wanted,
                    PaneEdge::ListHeight => self.settings.appearance.list_height = wanted,
                }
                // In den Grenzen speichern, sonst „klebt“ die Linie nach einem Zug über den Rand.
                let (folders, list) = self.pane_widths();
                let height = self.list_height();
                let a = &mut self.settings.appearance;
                match edge {
                    PaneEdge::Folders => a.folder_width = Some(folders.round() as u32),
                    PaneEdge::List => a.list_width = Some(list.round() as u32),
                    PaneEdge::ListHeight => a.list_height = Some(height.round() as u32),
                }
                Task::none()
            }
            Message::Layout(msg) => self.layout_update(msg),
            Message::PaneWidthDone => {
                self.save_settings();
                Task::none()
            }
            Message::ColorSchemeSelected(scheme) => {
                self.settings.appearance.color_scheme = scheme;
                self.save_settings();
                Task::none()
            }
            Message::LanguageSelected(language) => {
                self.settings.appearance.language = language;
                franko_core::i18n::set(language.resolve(self.locale.as_deref()));
                self.save_settings();
                Task::none()
            }
            Message::Frame => {
                if self.first_frame_seen {
                    return Task::none();
                }
                self.first_frame_seen = true;
                crate::graphics::first_frame();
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
                if std::mem::take(&mut self.welcome) {
                    return self.open_account_wizard();
                }
                Task::none()
            }
            Message::SelectSource(source) => {
                self.show_outbox = false;
                self.select_source(source)
            }
            Message::Refresh(source) => self.refresh(source),
            Message::RefreshAccount(account) => {
                self.account_menu = None;
                if let Some(engine) = self.engines.get(&account) {
                    engine.send(EngineCommand::SyncNow);
                }
                self.outbox_send_waiting()
            }
            Message::ToggleAccount(account) => {
                if let Some(a) = self.settings.account_mut(&account) {
                    a.collapsed = !a.collapsed;
                    self.save_settings();
                }
                Task::none()
            }
            Message::ToggleFolder(account, name) => {
                if let Some(a) = self.settings.account_mut(&account) {
                    if !a.folders.collapsed.remove(&name) {
                        a.folders.collapsed.insert(name);
                    }
                    self.save_settings();
                }
                Task::none()
            }
            Message::ListLoaded(generation, result) => self.list_loaded(generation, result),
            Message::RowsLoaded(generation, result) => {
                self.list.rows_pending = false;
                if generation != self.list.generation {
                    return self.request_rows();
                }
                match result {
                    Ok(rows) => {
                        let row_height = self.row_height();
                        self.list.add_rows(rows.mails, row_height);
                        self.list.add_titles(rows.titles);
                        // Verlauf einer Konversation, die beim Öffnen noch keinen Betreff hatte.
                        if let Some(c) = self.conversation.as_mut()
                            && !c.entry.titled()
                            && let Some(entry) = self.list.threads.entries.get(&c.key())
                        {
                            c.entry.subject = entry.subject.clone();
                            c.entry.participants = entry.participants.clone();
                        }
                        self.request_rows()
                    }
                    Err(e) => {
                        tracing::error!(error = %e, "Zeilen nicht gelesen");
                        Task::none()
                    }
                }
            }
            Message::ListScrolled(viewport) => {
                self.list.offset = viewport.absolute_offset().y;
                self.list.height = viewport.bounds().height;
                self.request_rows()
            }
            Message::SetSort(sort) => {
                self.list.query.sort = sort;
                self.requery()
            }
            Message::ToggleReverse => {
                self.list.query.reverse = !self.list.query.reverse;
                self.requery()
            }
            Message::ToggleFilter(filter) => {
                self.list.toggle(filter);
                self.requery()
            }
            Message::ClearFilters => {
                let q = &mut self.list.query;
                q.unread = false;
                q.flagged = false;
                q.attachments = false;
                self.requery()
            }
            Message::SelectMessage(id) => {
                self.focus = Area::List;
                self.select_message(id)
            }
            Message::OpenWindow(id) => {
                if let Some(r) = self.preview.as_mut() {
                    r.menu = false;
                }
                if self.viewing_role(Role::Drafts) {
                    let Some(store) = self.store.clone() else {
                        return Task::none();
                    };
                    let opener = self.opener();
                    return Task::perform(
                        engines::blocking(move || reader::fetch(&store, id, &[], opener.as_ref())),
                        move |r| Message::DraftFetched(id, r),
                    );
                }
                self.open_mail_window(id)
            }
            Message::MailLoaded(pane, id, result) => self.mail_loaded(pane, id, result),
            Message::Reader(pane, msg) => self.reader_update(pane, msg),
            Message::Html(pane, msg) => self.html_update(pane, msg),
            Message::Thread(msg) => self.thread_update(msg),
            Message::Search(msg) => self.search_update(msg),
            Message::Roles(msg) => self.roles_update(msg),
            Message::ScaleFactor(scale) => {
                if (scale - self.scale).abs() < 0.01 || !(0.5..=4.0).contains(&scale) {
                    return Task::none();
                }
                self.scale = scale;
                Task::batch(self.panes().into_iter().map(|p| self.html_layout(p)))
            }
            Message::OpenLink(url) => {
                // Eine Adresse in einer Mail: Franko schreibt selbst.
                if let Some(mail) = Mailto::parse(&url) {
                    return self.mail_to(&mail);
                }
                let lower = url.to_ascii_lowercase();
                if !["https://", "http://"].iter().any(|s| lower.starts_with(s)) {
                    return Task::none();
                }
                Task::perform(
                    engines::blocking(move || {
                        opener::open_browser(&url).map_err(|e| e.to_string())
                    }),
                    |r| {
                        if let Err(e) = r {
                            tracing::warn!(error = %e, "Link nicht geöffnet");
                        }
                        Message::Noop
                    },
                )
            }
            Message::WriteFiles(pane, mail, what, path) => Task::perform(
                engines::blocking(move || write_files(&mail, what, &path)),
                move |r| Message::FilesWritten(pane, r),
            ),
            Message::FilesWritten(pane, result) => {
                if let Some(r) = self.reader_mut(pane) {
                    r.note = Some(match result {
                        Ok(text) => text,
                        Err(e) => trf("Nicht gespeichert: {error}", &[("error", &e)]),
                    });
                }
                Task::none()
            }
            Message::ToggleSeen => match self.preview.as_ref().map(|r| r.id).or(self.list.selected)
            {
                Some(id) => self.toggle_seen(id),
                None => Task::none(),
            },
            Message::MarkReadDue(pane, id) => {
                if self.reader(pane).is_some_and(|r| r.id == id) {
                    self.set_seen(id, true)
                } else {
                    Task::none()
                }
            }
            Message::FlagsWritten(account, loads, result) => {
                if let Err(e) = result {
                    tracing::error!(error = %e, "Gelesen-Status nicht gespeichert");
                    return Task::none();
                }
                if let Some(engine) = self.engines.get(&account) {
                    engine.send(EngineCommand::QueueChanged);
                }
                // Kam inzwischen eine Liste an (oder lädt sie noch), kann sie den alten Stand
                // gelesen haben und die lokale Änderung überschreiben: frisch laden.
                let mut tasks = vec![self.load_folders(account)];
                if self.list.loads != loads || self.list.loading {
                    tasks.push(self.reload_list(false));
                }
                Task::batch(tasks)
            }
            Message::MarkReadSelected(value) => {
                self.settings.reading.mark_read = value;
                self.save_settings();
                Task::none()
            }
            Message::MonospaceSelected(value) => {
                self.settings.reading.monospace = value;
                self.save_settings();
                Task::none()
            }
            Message::PreferSelected(value) => {
                self.settings.reading.prefer = value;
                self.save_settings();
                Task::none()
            }
            Message::ExternalSelected(value) => {
                self.settings.reading.external = value;
                self.save_settings();
                Task::none()
            }
            Message::ApprovalRemoved(entry) => {
                self.settings.reading.approved.remove(&entry);
                self.save_settings();
                Task::none()
            }
            Message::SettingsPage(page) => {
                self.settings_page = page;
                self.rename = None;
                Task::none()
            }
            Message::OpenKeysPage => {
                self.settings_page = ui::settings_window::Page::Keys;
                self.rename = None;
                self.update(Message::OpenSettings)
            }
            Message::Key(window, key, modifiers) => {
                self.text_menu = None;
                self.key(window, key, modifiers)
            }
            Message::Modifiers(m) => {
                self.modifiers = m;
                Task::none()
            }
            Message::Resized(window, size) => {
                if self.windows.get(&window) == Some(&WindowKind::Main) {
                    self.main_width = size.width;
                    self.main_height = size.height;
                }
                if let Some(w) = self.mail_windows.get_mut(&window) {
                    w.width = size.width;
                }
                window::is_maximized(window).map(move |on| Message::WindowMaximized(window, on))
            }
            Message::Moved(window, at) => self.main_moved(window, at),
            Message::GeometrySettled(serial) => {
                self.geometry_settled(serial);
                Task::none()
            }
            Message::ScreenSize(window, size) => self.fit_to_screen(window, size),
            Message::Action(msg) => self.action_update(msg),
            Message::SummaryRefreshed(pane, summary) => {
                if let Some(r) = self.reader_mut(pane)
                    && r.id == summary.id
                {
                    r.summary = Some(*summary);
                }
                Task::none()
            }
            Message::Compose(window, msg) => self.compose_update(window, msg),
            Message::NewMail => self.new_mail(),
            Message::Respond(kind, pane) => {
                if let Pane::Window(window) = pane
                    && let Some(w) = self.mail_windows.get_mut(&window)
                {
                    w.overflow = false;
                }
                self.respond(kind, pane)
            }
            Message::RespondFetched(kind, result) => match result {
                Ok(Fetched {
                    summary,
                    mail: Some(mail),
                    ..
                }) => self.respond_to(kind, summary, mail),
                Ok(_) => self.show_toast(
                    tr("Die Mail ist noch nicht geladen – gleich noch einmal versuchen.")
                        .to_owned(),
                    None,
                ),
                Err(e) => self.show_toast(trf("Nicht möglich: {error}", &[("error", &e)]), None),
            },
            Message::DraftFetched(id, result) => match result {
                Ok(Fetched {
                    summary: Some(summary),
                    mail: Some(mail),
                    ..
                }) => self.reopen_draft(summary.folder, &mail),
                // Inhalt noch nicht im Cache: vom Server holen, dann weiter schreiben.
                Ok(Fetched {
                    summary: Some(summary),
                    mail: None,
                    ..
                }) => self.fetch_draft(id, summary.folder, summary.uid),
                _ => self.open_mail_window(id),
            },
            Message::DraftsRestored(Ok(drafts)) => self.restore_drafts(drafts),
            Message::DraftsRestored(Err(e)) => {
                tracing::error!(error = %e, "Entwürfe nicht gelesen");
                Task::none()
            }
            Message::KnownLoaded(Ok(list)) => {
                self.known = Arc::new(list);
                Task::none()
            }
            Message::KnownLoaded(Err(e)) => {
                tracing::warn!(error = %e, "Adressen nicht gelesen");
                Task::none()
            }
            Message::QueueChanged(account) => {
                if let Some(engine) = self.engines.get(&account) {
                    engine.send(EngineCommand::QueueChanged);
                }
                self.load_folders(account)
            }
            Message::Outbox(msg) => self.outbox_update(msg),
            Message::CloseRequested(window) => {
                if self.composers.contains_key(&window) {
                    self.compose_update(window, ComposeMsg::CloseRequested)
                } else if self.windows.get(&window) == Some(&WindowKind::Main) {
                    self.close_main(window)
                } else {
                    Task::none()
                }
            }
            Message::System(msg) => self.system_update(msg),
            Message::About(msg) => self.about_update(msg),
            Message::Help(topic) => self.open_help(topic),
            Message::FileDropped(window, path) => {
                if self.composers.contains_key(&window) {
                    self.compose_update(window, ComposeMsg::Files(vec![path]))
                } else {
                    Task::none()
                }
            }
            Message::Backspace(window, captured, modifiers) => {
                if self.composers.contains_key(&window) {
                    self.compose_backspace(window)
                } else if captured {
                    Task::none()
                } else {
                    self.key(window, Key::Named(Named::Backspace), modifiers)
                }
            }
            Message::SendDelaySelected(seconds) => {
                self.settings.writing.send_delay = seconds;
                self.save_settings();
                Task::none()
            }
            Message::IdentityEditor(account, n, mode) => {
                if let Some(i) = self
                    .settings
                    .accounts
                    .iter_mut()
                    .find(|a| a.id == account)
                    .and_then(|a| a.identities.get_mut(n))
                {
                    i.editor = mode;
                    self.save_settings();
                }
                Task::none()
            }
            Message::SaveSentCopy(account, on) => {
                if let Some(a) = self.settings.accounts.iter_mut().find(|a| a.id == account) {
                    a.save_sent_copy = on;
                    self.save_settings();
                }
                Task::none()
            }
            Message::Copy(text) => {
                self.text_menu = None;
                iced::clipboard::write(text)
            }
            Message::CopyPrimary(text) => copy_primary(text),
            Message::TextMenu(menu) => {
                self.text_menu = menu;
                Task::none()
            }
            Message::Noop => Task::none(),
            Message::AccountColor(id, color) => {
                if let Some(a) = self.settings.accounts.iter_mut().find(|a| a.id == id) {
                    a.color = color;
                    self.save_settings();
                }
                Task::none()
            }
            Message::Window(id, cmd) => self.window_bar_command(id, cmd),
            Message::WindowMaximized(id, on) => {
                if on {
                    self.maximized.insert(id);
                } else {
                    self.maximized.remove(&id);
                }
                self.remember_geometry(id, on)
            }
            Message::SystemTitlebar(on) => {
                self.settings.appearance.system_titlebar = on;
                self.save_settings();
                // Offene Fenster wechseln sofort (unter macOS erst beim nächsten Öffnen).
                if cfg!(target_os = "macos") {
                    return Task::none();
                }
                Task::batch(
                    self.windows
                        .keys()
                        .chain(self.composers.keys())
                        .copied()
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .map(window::toggle_decorations::<Message>),
                )
            }
            Message::Contacts(m) => self.contacts_update(m),
            Message::Signatures(m) => self.signatures_update(m),
            Message::Spell(m) => self.spell_update(m),
            Message::Identity(m) => self.identities_update(m),
        }
    }

    /// Nach dem Öffnen des Caches: unterbrochene Sendungen markieren, Postausgang lesen und
    /// anstoßen, offene Entwürfe wieder öffnen.
    fn restore_composers(&mut self) -> Task<Message> {
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        let opener = self.opener();
        let restore = Task::perform(
            engines::blocking(move || {
                let n = store.outbox_recover().map_err(|e| e.to_string())?;
                if n > 0 {
                    tracing::warn!(count = n, "Versand beim letzten Mal unterbrochen");
                }
                compose::open_drafts(&store, opener.as_ref())
            }),
            Message::DraftsRestored,
        );
        Task::batch([
            restore.chain(self.load_outbox()),
            Task::done(Message::Outbox(OutboxMsg::Kick)),
        ])
    }

    // --------------------------------------------------------------------------------------------
    // Liste

    /// Ordner → Konto neu aufbauen.
    fn index_folders(&mut self) {
        self.folder_account.clear();
        self.folder_names.clear();
        self.roles.clear();
        for (index, account) in self.settings.accounts.iter().enumerate() {
            if let Some(list) = self.folders.get(&account.id) {
                for f in list {
                    self.folder_account.insert(f.id, index);
                    self.folder_names.insert(f.id, f.display_name());
                }
                self.roles.insert(
                    account.id.clone(),
                    folders::AccountRoles::new(list, &account.folders),
                );
            }
        }
    }

    /// Ordner, deren Mails eine Ansicht zeigt.
    fn source_folders(&self, source: Source) -> Vec<FolderId> {
        match source {
            Source::Folder(id) => vec![id],
            Source::Role(account, role) => self.role_folders(Some(account), role),
            Source::Shared(role) => self.shared_folders(role),
        }
    }

    /// Ordner und Konto zu einer Ordner-ID.
    fn folder_by_id(&self, id: FolderId) -> Option<(&AccountId, &Folder)> {
        self.folders
            .iter()
            .find_map(|(a, list)| list.iter().find(|f| f.id == id).map(|f| (a, f)))
    }

    /// Überschrift der Liste.
    pub fn list_title(&self) -> String {
        match self.list.source {
            Source::Shared(role) | Source::Role(_, role) => {
                main_window::role_title(role).to_owned()
            }
            Source::Folder(id) => self
                .folder_by_id(id)
                .map(|(_, f)| f.display_name())
                .unwrap_or_default(),
        }
    }

    /// Bittet die Engines, Ordner einer Ansicht sofort abzugleichen; `only_manual`: nur die, die
    /// sie nicht von selbst abgleichen.
    fn sync_source(&self, source: Source, only_manual: bool) {
        for id in self.source_folders(source) {
            if let Some((account, folder)) = self.folder_by_id(id)
                && folder.info.selectable
                && !(only_manual && folder.info.auto_sync())
                && let Some(engine) = self.engines.get(account)
            {
                engine.send(EngineCommand::SyncFolder(id));
            }
        }
    }

    /// „Senden und empfangen“ für eine Ansicht.
    fn refresh(&mut self, source: Source) -> Task<Message> {
        self.folder_menu = None;
        self.sync_source(source, false);
        self.outbox_send_waiting()
    }

    fn select_source(&mut self, source: Source) -> Task<Message> {
        self.sync_source(source, true);
        // Ein anderer Ordner beendet die Suche (ohne die vorige Ansicht).
        let _ = self.end_search(false);
        self.focus = Area::Folders;
        self.list.source = source;
        self.list.selected = None;
        self.list.marked.clear();
        self.list.anchor = None;
        self.preview = None;
        self.conversation = None;
        self.folder_menu = None;
        self.list.expanded.clear();
        self.list.offset = 0.0;
        self.list.rows.clear();
        self.list.ids = Arc::default();
        self.list.order = Arc::default();
        self.list.offsets = Arc::default();
        self.list.loaded = false;
        Task::batch([
            operation::scroll_to(
                main_window::ids::LIST_SCROLL,
                AbsoluteOffset {
                    x: None,
                    y: Some(0.0),
                },
            ),
            self.reload_list(true),
        ])
    }

    /// Sortierung oder Filter geändert.
    fn requery(&mut self) -> Task<Message> {
        self.list.offset = 0.0;
        Task::batch([
            operation::scroll_to(
                main_window::ids::LIST_SCROLL,
                AbsoluteOffset {
                    x: None,
                    y: Some(0.0),
                },
            ),
            self.reload_list(true),
        ])
    }

    /// Lädt die IDs der Ansicht neu. `fresh`: Ansicht hat sich geändert, laufende Ladevorgänge
    /// sind überholt; sonst (Abgleich meldet Neues) höchstens ein Ladevorgang gleichzeitig.
    fn reload_list(&mut self, fresh: bool) -> Task<Message> {
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        if self.list.loading && !fresh {
            self.list.stale = true;
            return Task::none();
        }
        let searching = self.search.active();
        let folders = if searching {
            self.search_folders()
        } else {
            self.source_folders(self.list.source)
        };
        self.list.folders = folders.clone();
        self.list.loading = true;
        self.list.stale = false;
        self.list.generation += 1;
        let generation = self.list.generation;
        let mut query = self.list.query;
        let range = self.list.range(self.row_height());
        let window = range.start.saturating_sub(32)..range.end + 32;
        if searching {
            query.since = self.search.period.since(self.now().timestamp().as_second());
            let search = self.search.query.clone();
            let server = self.search.server.clone();
            self.list.own = Vec::new();
            return Task::perform(
                engines::blocking(move || {
                    reader::load_search(&store, &folders, &search, query, &server, window)
                }),
                move |r| Message::ListLoaded(generation, r),
            );
        }
        let threaded = self.threads_on(self.list.source);
        let own = if threaded {
            self.own_reply_folders(self.list.source)
        } else {
            Vec::new()
        };
        self.list.own = own.clone();
        Task::perform(
            engines::blocking(move || {
                if threaded {
                    reader::load_threaded(&store, &folders, &own, query, window)
                } else {
                    reader::load_list(&store, &folders, query, window)
                }
            }),
            move |r| Message::ListLoaded(generation, r),
        )
    }

    fn list_loaded(&mut self, generation: u64, result: Result<ListPage, String>) -> Task<Message> {
        self.list.loads += 1;
        if generation != self.list.generation {
            return Task::none();
        }
        self.list.loading = false;
        match result {
            Ok(page) => {
                let row_height = self.row_height();
                self.list.set_page(&page, row_height, self.member_height());
                self.list.prune_selection();
                self.list.rows.clear();
                self.list.add_rows(page.rows, row_height);
                self.list.loaded = true;
                let max = (self.list.total_height(row_height) - self.list.height).max(0.0);
                self.list.offset = self.list.offset.min(max);
                // Verlauf in der Vorschau aktuell halten (neue Mail in der Konversation).
                if let Some(c) = self.conversation.as_ref()
                    && let Some(entry) = self.list.threads.entries.get(&c.key())
                    && entry.members != c.entry.members
                {
                    let key = c.key();
                    self.conversation = None;
                    return Task::batch([self.select_thread(key), self.request_rows()]);
                }
            }
            Err(e) => tracing::error!(error = %e, "Liste nicht gelesen"),
        }
        if self.list.stale {
            return self.reload_list(false);
        }
        self.request_rows()
    }

    /// Lädt fehlende Zeilen des sichtbaren Bereichs.
    fn request_rows(&mut self) -> Task<Message> {
        if self.list.rows_pending {
            return Task::none();
        }
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        let missing = self.list.missing(self.row_height());
        if missing.is_empty() {
            return Task::none();
        }
        self.list.rows_pending = true;
        let generation = self.list.generation;
        Task::perform(
            engines::blocking(move || reader::load_rows(&store, &missing)),
            move |r| Message::RowsLoaded(generation, r),
        )
    }

    /// Wählt eine Mail in der Liste und zeigt sie in der Vorschau.
    fn select_message(&mut self, id: i64) -> Task<Message> {
        self.folder_menu = None;
        if reader::is_thread(id) {
            return self.select_thread(id);
        }
        self.conversation = None;
        self.list.select_single(id);
        if self.preview.as_ref().is_some_and(|r| r.id == id) {
            return Task::none();
        }
        let summary = self.list.rows.get(&id).cloned();
        self.preview = Some(Reader::new(id, summary));
        self.load_reader(Pane::Preview, id)
    }

    /// Bewegt die Auswahl (Tastatur) und hält sie sichtbar.
    fn move_selection(&mut self, delta: isize) -> Task<Message> {
        let Some(id) = self.list.neighbour(delta) else {
            return Task::none();
        };
        let mut tasks = vec![self.select_message(id)];
        let row_height = self.row_height();
        if let Some(index) = self.list.index_of(id)
            && let Some(offset) = self.list.scroll_to_show(index, row_height)
        {
            self.list.offset = offset;
            tasks.push(operation::scroll_to(
                main_window::ids::LIST_SCROLL,
                AbsoluteOffset {
                    x: None,
                    y: Some(offset),
                },
            ));
            tasks.push(self.request_rows());
        }
        Task::batch(tasks)
    }

    /// Einträge unter „Gemeinsam“ in der Ordnerleiste: der Posteingang (wenn an) und die
    /// gewählten Rollen – leer, wenn die Ansicht aus ist oder weniger als zwei Konten dazugehören.
    pub fn shared_view(&self) -> Vec<Role> {
        if !self.settings.shared_shown() {
            return Vec::new();
        }
        let shared = &self.settings.shared;
        shared
            .inbox
            .then_some(Role::Inbox)
            .into_iter()
            .chain(shared.roles.iter().map(|r| Role::from(*r)))
            .collect()
    }

    /// Ansicht beim Start und wenn die gewählte verschwindet: der gemeinsame Posteingang, sonst
    /// der des ersten Kontos.
    pub fn home_source(&self) -> Source {
        if self.shared_view().contains(&Role::Inbox) || self.settings.accounts.is_empty() {
            Source::Shared(Role::Inbox)
        } else {
            Source::Role(0, Role::Inbox)
        }
    }

    /// Wechselt zur [`Franko::home_source`], wenn die gewählte gemeinsame Ansicht nicht mehr in
    /// der Ordnerleiste steht (Einstellung geändert, Konto hinzugekommen, weg oder nicht mehr
    /// dabei).
    pub(crate) fn ensure_source(&mut self) -> Task<Message> {
        match self.list.source {
            Source::Shared(role) if !self.shared_view().contains(&role) => {
                let home = self.home_source();
                if home == self.list.source {
                    return Task::none();
                }
                self.update(Message::SelectSource(home))
            }
            _ => Task::none(),
        }
    }

    /// → / ← in der Ordnerleiste: gewählten Eintrag mit Unterordnern auf- bzw. zuklappen.
    fn fold_source(&mut self, collapse: bool) -> Task<Message> {
        let source = self.list.source;
        let found = self.source_account(source).and_then(|index| {
            let account = self.settings.accounts.get(index)?;
            let list = self.folders.get(&account.id)?;
            let roles = self.roles.get(&account.id)?;
            folders::open_tree(list, roles, &account.folders)
                .into_iter()
                .find(|row| match &row.item {
                    folders::TreeItem::Role { role, .. } => source == Source::Role(index, *role),
                    folders::TreeItem::Folder { folder, .. } => source == Source::Folder(folder.id),
                })
                .filter(|row| row.collapsed != collapse)
                .and_then(|row| Some((account.id.clone(), row.fold?.to_owned())))
        });
        match found {
            Some((account, name)) => self.update(Message::ToggleFolder(account, name)),
            None => Task::none(),
        }
    }

    /// Einträge der Ordnerleiste in Reihenfolge (für ↑/↓).
    fn source_order(&self) -> Vec<Source> {
        let mut out: Vec<Source> = self.shared_view().into_iter().map(Source::Shared).collect();
        for (index, account) in self.settings.accounts.iter().enumerate() {
            if account.collapsed {
                continue;
            }
            let (Some(list), Some(roles)) =
                (self.folders.get(&account.id), self.roles.get(&account.id))
            else {
                continue;
            };
            for row in folders::open_tree(list, roles, &account.folders) {
                match row.item {
                    folders::TreeItem::Role { role, .. } => out.push(Source::Role(index, role)),
                    folders::TreeItem::Folder { folder, .. } if folder.info.selectable => {
                        out.push(Source::Folder(folder.id));
                    }
                    folders::TreeItem::Folder { .. } => {}
                }
            }
        }
        out
    }

    // --------------------------------------------------------------------------------------------
    // Mail anzeigen

    pub fn reader(&self, pane: Pane) -> Option<&Reader> {
        match pane {
            Pane::Preview => self.preview.as_ref(),
            Pane::Window(id) => self.mail_windows.get(&id).map(|w| &w.reader),
        }
    }

    fn reader_mut(&mut self, pane: Pane) -> Option<&mut Reader> {
        match pane {
            Pane::Preview => self.preview.as_mut(),
            Pane::Window(id) => self.mail_windows.get_mut(&id).map(|w| &mut w.reader),
        }
    }

    fn panes(&self) -> Vec<Pane> {
        let mut out = vec![Pane::Preview];
        out.extend(self.mail_windows.keys().map(|id| Pane::Window(*id)));
        out
    }

    fn load_reader(&self, pane: Pane, id: i64) -> Task<Message> {
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        // Eigene Antworten im Verlauf: aus Gesendet aller Konten, auch außerhalb von „Gemeinsam“.
        let sent = self.role_folders(None, Role::Sent);
        let opener = self.opener();
        Task::perform(
            engines::blocking(move || reader::fetch(&store, id, &sent, opener.as_ref())),
            move |r| Message::MailLoaded(pane, id, r),
        )
    }

    fn mail_loaded(
        &mut self,
        pane: Pane,
        id: i64,
        result: Result<Fetched, String>,
    ) -> Task<Message> {
        let Some(r) = self.reader_mut(pane) else {
            return Task::none();
        };
        if r.id != id {
            return Task::none();
        }
        match result {
            Err(e) => {
                r.state = MailState::Failed(e);
                Task::none()
            }
            Ok(fetched) => {
                if fetched.summary.is_some() {
                    r.summary = fetched.summary;
                }
                match fetched.mail {
                    Some(mail) => {
                        r.state = MailState::Ready(mail.clone());
                        r.thumbs.clear();
                        // Nebenher: Große Fotos sollen die Mail nicht aufhalten.
                        let scale = self.scale;
                        let thumbs = if mail.mail.attachments.iter().any(reader::has_thumbnail) {
                            Task::perform(
                                engines::blocking(move || Ok(reader::thumbnails(&mail, scale))),
                                move |r: Result<_, String>| {
                                    let list = r.unwrap_or_default();
                                    Message::Reader(pane, ReaderMsg::Thumbs(id, list))
                                },
                            )
                        } else {
                            Task::none()
                        };
                        Task::batch([
                            thumbs,
                            self.html_prepare(pane, fetched.wrote_to_sender),
                            self.schedule_mark_read(pane, id),
                        ])
                    }
                    None => match r.location() {
                        Some((folder, uid)) => {
                            r.state = MailState::Fetching;
                            if let Some(engine) = self
                                .folder_by_id(folder)
                                .and_then(|(a, _)| self.engines.get(a))
                            {
                                engine.send(EngineCommand::FetchBody(folder, uid));
                            }
                            Task::none()
                        }
                        None => {
                            r.state = MailState::Missing;
                            Task::none()
                        }
                    },
                }
            }
        }
    }

    /// Die Engine hat einen angeforderten Inhalt geholt (oder nicht).
    fn body_arrived(&mut self, folder: FolderId, uid: u32, found: bool) -> Task<Message> {
        let mut tasks = vec![
            self.conversation_body_arrived(folder, uid, found),
            self.transfers_body_arrived(folder, uid, found),
            self.draft_body_arrived(folder, uid, found),
        ];
        for pane in self.panes() {
            let Some(r) = self.reader_mut(pane) else {
                continue;
            };
            if r.location() != Some((folder, uid)) || !matches!(r.state, MailState::Fetching) {
                continue;
            }
            if found {
                r.state = MailState::Loading;
                let id = r.id;
                tasks.push(self.load_reader(pane, id));
            } else {
                r.state = MailState::Missing;
            }
        }
        Task::batch(tasks)
    }

    fn schedule_mark_read(&mut self, pane: Pane, id: i64) -> Task<Message> {
        let seen = self
            .reader(pane)
            .and_then(|r| r.summary.as_ref())
            .is_none_or(|s| s.seen);
        // „Nur Liste“: Die Vorschau ist nicht zu sehen, also auch nicht gelesen.
        let hidden = pane == Pane::Preview
            && self.settings.appearance.reading_pane == franko_core::layout::ReadingPane::Off;
        if seen || hidden {
            return Task::none();
        }
        match self.settings.reading.mark_read.delay_secs() {
            None => Task::none(),
            Some(0) => self.set_seen(id, true),
            // Der Timer entsteht erst im Executor (Tokio), nicht im UI-Thread.
            Some(secs) => Task::perform(
                async move { tokio::time::sleep(Duration::from_secs(u64::from(secs))).await },
                move |()| Message::MarkReadDue(pane, id),
            ),
        }
    }

    /// Zeile einer Mail, wo immer sie gerade bekannt ist.
    fn find_summary(&self, id: i64) -> Option<MessageSummary> {
        self.list
            .rows
            .get(&id)
            .cloned()
            .or_else(|| {
                self.panes()
                    .into_iter()
                    .filter_map(|p| self.reader(p))
                    .find(|r| r.id == id)
                    .and_then(|r| r.summary.clone())
            })
            .or_else(|| self.conversation_summary(id))
    }

    fn toggle_seen(&mut self, id: i64) -> Task<Message> {
        if reader::is_thread(id) {
            return self.toggle_thread_seen(id);
        }
        match self.find_summary(id) {
            Some(s) => self.set_seen(id, !s.seen),
            None => Task::none(),
        }
    }

    /// Setzt oder entfernt `\Seen`: sofort in der Oberfläche und im Cache, zum Server über die
    /// Offline-Warteschlange.
    fn set_seen(&mut self, id: i64, seen: bool) -> Task<Message> {
        let Some(summary) = self.find_summary(id) else {
            return Task::none();
        };
        if summary.seen == seen {
            return Task::none();
        }
        let Some((account, _)) = self.folder_by_id(summary.folder) else {
            return Task::none();
        };
        let account = account.clone();
        let update = |s: &mut MessageSummary| {
            s.seen = seen;
            s.flags.retain(|f| !f.eq_ignore_ascii_case("\\Seen"));
            if seen {
                s.flags.push("\\Seen".to_owned());
            }
        };
        if let Some(s) = self.list.rows.get_mut(&id) {
            update(s);
        }
        for pane in self.panes() {
            if let Some(r) = self.reader_mut(pane)
                && r.id == id
                && let Some(s) = r.summary.as_mut()
            {
                update(s);
            }
        }
        self.thread_seen_changed(id, seen);
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        let flag = vec!["\\Seen".to_owned()];
        let (add, remove) = if seen {
            (flag, Vec::new())
        } else {
            (Vec::new(), flag)
        };
        let job_account = account.clone();
        let loads = self.list.loads;
        let message = summary.id;
        Task::perform(
            self.writer.write(move || {
                // Cache und Warteschlange in einem Schritt (siehe `Store::queue_flags`).
                store
                    .queue_flags(&job_account, message, &add, &remove, unix_now())
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }),
            move |r| Message::FlagsWritten(account.clone(), loads, r),
        )
    }

    fn open_mail_window(&mut self, id: i64) -> Task<Message> {
        let Some(id) = self.mail_for_row(id) else {
            return Task::none();
        };
        let summary = self.find_summary(id);
        let order = if self.list.index_of(id).is_some() {
            Arc::new(
                self.list
                    .ids
                    .iter()
                    .copied()
                    .filter(|i| !reader::is_thread(*i))
                    .collect(),
            )
        } else {
            Arc::new(vec![id])
        };
        let settings = mail_window_settings();
        let width = settings.size.width;
        let (window, open) = self.open_window(settings, WindowKind::Mail);
        self.mail_windows.insert(
            window,
            MailWindow::new(Reader::new(id, summary), order, width),
        );
        Task::batch([open, self.load_reader(Pane::Window(window), id)])
    }

    fn reader_update(&mut self, pane: Pane, msg: ReaderMsg) -> Task<Message> {
        let crypto = self.crypto.clone();
        let secrets = self.secrets.clone();
        let Some(r) = self.reader_mut(pane) else {
            return Task::none();
        };
        let loaded = r.loaded().cloned();
        match msg {
            ReaderMsg::View(view) => {
                r.view = view;
                r.menu = false;
                r.files = false;
                Task::none()
            }
            ReaderMsg::Menu(open) => {
                r.menu = open;
                Task::none()
            }
            ReaderMsg::Files(open) => {
                r.files = open;
                Task::none()
            }
            ReaderMsg::ToggleEmbedded(i) => {
                if !r.expanded.remove(&i) {
                    r.expanded.insert(i);
                }
                Task::none()
            }
            ReaderMsg::Hover(target) => {
                r.hover = target;
                Task::none()
            }
            ReaderMsg::Thumbs(id, list) => {
                if r.id == id {
                    r.thumbs = list.into_iter().collect();
                }
                Task::none()
            }
            ReaderMsg::OpenAttachment(i) => {
                r.files = false;
                let Some(mail) = loaded else {
                    return Task::none();
                };
                Task::perform(
                    engines::blocking(move || {
                        let a = mail
                            .mail
                            .attachments
                            .get(i)
                            .ok_or_else(|| tr("Anhang fehlt").to_owned())?;
                        reader::open_attachment(a)
                            .map(|_| trf("Geöffnet: {name}", &[("name", &a.name)]))
                    }),
                    move |r| Message::FilesWritten(pane, r),
                )
            }
            ReaderMsg::SaveAttachment(i) => {
                r.files = false;
                let Some(mail) = loaded else {
                    return Task::none();
                };
                let name = mail
                    .mail
                    .attachments
                    .get(i)
                    .map(|a| franko_mime::sanitize_file_name(&a.name))
                    .unwrap_or_default();
                save_dialog(pane, mail, SaveWhat::Attachment(i), name)
            }
            ReaderMsg::SaveAll => {
                let Some(mail) = loaded else {
                    return Task::none();
                };
                Task::perform(
                    rfd::AsyncFileDialog::new().pick_folder(),
                    move |dir| match dir {
                        Some(dir) => Message::WriteFiles(
                            pane,
                            mail.clone(),
                            SaveWhat::All,
                            dir.path().to_path_buf(),
                        ),
                        None => Message::Noop,
                    },
                )
            }
            ReaderMsg::SaveSource => {
                let Some(mail) = loaded else {
                    return Task::none();
                };
                let subject = mail
                    .mail
                    .subject
                    .as_deref()
                    .map(franko_mime::sanitize_file_name)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| tr("Nachricht").to_owned());
                save_dialog(pane, mail, SaveWhat::Source, format!("{subject}.eml"))
            }
            ReaderMsg::Seal => {
                r.seal.open = !r.seal.open;
                Task::none()
            }
            ReaderMsg::Passphrase(value) => {
                zeroize::Zeroize::zeroize(&mut *r.seal.passphrase);
                *r.seal.passphrase = value;
                r.seal.error = None;
                Task::none()
            }
            ReaderMsg::Remember(on) => {
                r.seal.remember = on;
                Task::none()
            }
            ReaderMsg::Unlock => {
                let keys = match loaded.as_deref().map(|l| &l.crypt) {
                    Some(crate::crypto::Crypt::Locked(keys)) => keys.clone(),
                    _ => return Task::none(),
                };
                if r.seal.passphrase.is_empty() || r.seal.busy {
                    return Task::none();
                }
                let Some(crypto) = crypto else {
                    return Task::none();
                };
                let passphrase = Secret::new(r.seal.passphrase.as_str());
                zeroize::Zeroize::zeroize(&mut *r.seal.passphrase);
                r.seal.busy = true;
                let remember = r.seal.remember.then_some(secrets).flatten();
                Task::perform(
                    engines::blocking(move || {
                        // Der erste Schlüssel, zu dem die Passphrase passt.
                        let mut last = None;
                        for key in &keys {
                            match crypto.unlock(&key.key, &passphrase, remember.as_deref()) {
                                Ok(()) => return Ok(()),
                                Err(e) => last = Some(e),
                            }
                        }
                        Err(last.unwrap_or_default())
                    }),
                    move |r| Message::Reader(pane, ReaderMsg::Unlocked(r)),
                )
            }
            ReaderMsg::Unlocked(result) => {
                r.seal.busy = false;
                match result {
                    Ok(()) => {
                        r.seal.error = None;
                        let id = r.id;
                        self.load_reader(pane, id)
                    }
                    Err(e) => {
                        r.seal.error = Some(e);
                        Task::none()
                    }
                }
            }
            ReaderMsg::Trust(key, trusted) => {
                let Some(crypto) = crypto else {
                    return Task::none();
                };
                Task::perform(
                    engines::blocking(move || crypto.set_trusted(&key, trusted)),
                    move |r| Message::Reader(pane, ReaderMsg::TrustChanged(r)),
                )
            }
            ReaderMsg::AcceptKey(email, key) => {
                let Some(crypto) = crypto else {
                    return Task::none();
                };
                Task::perform(
                    engines::blocking(move || crypto.accept_key(&email, &key)),
                    move |r| Message::Reader(pane, ReaderMsg::TrustChanged(r)),
                )
            }
            ReaderMsg::AcceptOffer(email, fpr) => {
                let Some(crypto) = crypto else {
                    return Task::none();
                };
                Task::perform(
                    engines::blocking(move || crypto.accept_offer(&email, &fpr)),
                    move |r| Message::Reader(pane, ReaderMsg::TrustChanged(r)),
                )
            }
            ReaderMsg::RejectOffer(email, fpr) => {
                let Some(crypto) = crypto else {
                    return Task::none();
                };
                Task::perform(
                    engines::blocking(move || {
                        crypto.reject_offer(&email, &fpr).map(|()| (email, fpr))
                    }),
                    move |r| Message::Reader(pane, ReaderMsg::OfferRejected(r)),
                )
            }
            ReaderMsg::OfferRejected(result) => match result {
                Ok(rejected) => {
                    r.seal.rejected = Some(rejected);
                    let id = r.id;
                    self.load_reader(pane, id)
                }
                Err(e) => {
                    r.note = Some(e);
                    Task::none()
                }
            },
            ReaderMsg::RestoreOffer(email, fpr) => {
                let Some(crypto) = crypto else {
                    return Task::none();
                };
                r.seal.rejected = None;
                Task::perform(
                    engines::blocking(move || crypto.restore_offer(&email, &fpr)),
                    move |r| Message::Reader(pane, ReaderMsg::TrustChanged(r)),
                )
            }
            ReaderMsg::LookupSigner(signer, sender) => {
                let Some(crypto) = crypto else {
                    return Task::none();
                };
                if r.seal.lookup_busy {
                    return Task::none();
                }
                r.seal.lookup_busy = true;
                r.seal.lookup_note = None;
                let dirs = self.settings.crypto.directories_in_order();
                Task::perform(
                    async move {
                        // Erst nach Adresse (bestätigt, wird angenommen), dann nach Fingerabdruck
                        // (nur Angebot). Eine kurze Key-ID reicht dafür nicht. Der Treffer nach
                        // Adresse genügt nur, wenn er die Signatur prüfen kann – nach einem
                        // Schlüsselwechsel liefert das Verzeichnis dort den neuen Schlüssel.
                        let emails: Vec<String> = sender.into_iter().collect();
                        let found = crypto.lookup(emails.clone(), dirs.clone(), true).await;
                        let by_address = !found.found.is_empty() || !found.offered.is_empty();
                        if by_address && crypto.knows_signer(&signer) {
                            return true;
                        }
                        crypto.lookup_fingerprint(signer, emails, dirs).await || by_address
                    },
                    move |found| Message::Reader(pane, ReaderMsg::SignerLooked(found)),
                )
            }
            ReaderMsg::SignerLooked(found) => {
                r.seal.lookup_busy = false;
                let id = r.id;
                r.seal.lookup_note = (!found).then(|| tr("Kein Schlüssel gefunden.").to_owned());
                self.contacts_sync_keys();
                self.load_reader(pane, id)
            }
            ReaderMsg::TrustChanged(result) => match result {
                Ok(()) => {
                    let id = r.id;
                    self.contacts_sync_keys();
                    self.load_reader(pane, id)
                }
                Err(e) => {
                    r.note = Some(e);
                    Task::none()
                }
            },
            ReaderMsg::KeyMail(m) => self.key_mail_update(pane, m),
            ReaderMsg::Previous | ReaderMsg::Next => {
                let Pane::Window(window) = pane else {
                    return Task::none();
                };
                let delta = if matches!(msg, ReaderMsg::Next) {
                    1
                } else {
                    -1
                };
                self.window_step(window, delta)
            }
        }
    }

    /// Blättert im Mail-Fenster zur vorigen/nächsten Mail der Liste.
    fn window_step(&mut self, window: window::Id, delta: isize) -> Task<Message> {
        let Some(next) = self
            .mail_windows
            .get(&window)
            .and_then(|w| w.neighbour(delta))
        else {
            return Task::none();
        };
        let summary = self.find_summary(next);
        if let Some(w) = self.mail_windows.get_mut(&window) {
            w.reader = Reader::new(next, summary);
        }
        self.load_reader(Pane::Window(window), next)
    }

    // --------------------------------------------------------------------------------------------
    // Tastatur

    fn key(&mut self, window: window::Id, key: Key, modifiers: Modifiers) -> Task<Message> {
        if let Some(command) = self.capture
            && self.windows.get(&window) == Some(&WindowKind::Settings)
        {
            self.capture_key(command, &key, modifiers);
            return Task::none();
        }
        if self.rename.is_some()
            && key.as_ref() == Key::Named(Named::Escape)
            && self.windows.get(&window) == Some(&WindowKind::Settings)
        {
            self.rename = None;
            return Task::none();
        }
        if key.as_ref() == Key::Named(Named::F1) {
            return self.open_help(self.help_topic(window));
        }
        if modifiers.command() && !modifiers.shift() && key.as_ref() == Key::Character(",") {
            return self.update(Message::OpenSettings);
        }
        if self.composers.contains_key(&window) {
            if self.command_for(&key, modifiers) == Some(franko_core::keys::Command::NewMail) {
                return self.new_mail();
            }
            return self.compose_update(window, ComposeMsg::Key(key, modifiers));
        }
        // Rückfrage, Menüs und Ziehen gehen vor.
        if let Some(_confirm) = &self.confirm {
            return match key.as_ref() {
                Key::Named(Named::Escape) => self.action_update(ActionMsg::Confirm(false)),
                Key::Named(Named::Enter) => self.action_update(ActionMsg::Confirm(true)),
                _ => Task::none(),
            };
        }
        if key.as_ref() == Key::Named(Named::Escape) {
            if self.drag.active {
                self.drag.cancel();
                return Task::none();
            }
            let pane = match self.windows.get(&window) {
                Some(WindowKind::Main) => Some(Pane::Preview),
                Some(WindowKind::Mail) => Some(Pane::Window(window)),
                _ => None,
            };
            if let Some(r) = pane.and_then(|pane| self.reader_mut(pane))
                && (r.menu || r.files)
            {
                r.menu = false;
                r.files = false;
                return Task::none();
            }
            if let Some(w) = self.mail_windows.get_mut(&window)
                && w.overflow
            {
                w.overflow = false;
                return Task::none();
            }
            if self.row_menu.is_some() || self.overflow || self.folder_form.is_some() {
                self.row_menu = None;
                self.overflow = false;
                self.folder_form = None;
                return Task::none();
            }
            if self.search.active() && self.windows.get(&window) == Some(&WindowKind::Main) {
                return self.search_update(SearchMsg::Clear);
            }
        }
        // Tab wechselt die Eingabefelder (im Hauptfenster: die Bereiche, siehe `main_key`).
        if key.as_ref() == Key::Named(Named::Tab)
            && !modifiers.command()
            && !modifiers.alt()
            && !matches!(self.windows.get(&window), Some(WindowKind::Main) | None)
        {
            return ui::focus::cycle(window, !modifiers.shift());
        }
        if let Some(task) = self.menu_key(window, &key, modifiers) {
            return task;
        }
        match self.windows.get(&window) {
            Some(WindowKind::Mail) => {
                if let Some(command) = self.command_for(&key, modifiers) {
                    return self.window_command(window, command);
                }
                if modifiers.command() || modifiers.alt() {
                    return Task::none();
                }
                self.mail_window_key(window, key)
            }
            Some(WindowKind::Main) => {
                let arrow = matches!(key.as_ref(), Key::Named(Named::ArrowDown | Named::ArrowUp));
                if arrow
                    && modifiers.shift()
                    && !modifiers.command()
                    && !modifiers.alt()
                    && self.focus == Area::List
                {
                    let delta = if key.as_ref() == Key::Named(Named::ArrowDown) {
                        1
                    } else {
                        -1
                    };
                    return self.extend_selection(delta);
                }
                if let Some(command) = self.command_for(&key, modifiers) {
                    return self.run_command(command);
                }
                if modifiers.command() || modifiers.alt() {
                    return Task::none();
                }
                self.main_key(key, modifiers)
            }
            _ => Task::none(),
        }
    }

    /// Menüs öffnen: Shift+F10 oder die Menütaste das Menü des Bereichs mit dem Fokus (Mail,
    /// Ordner, Ansichten der Mail), F10 das „…“ der Aktionsleiste. Ein zweiter Druck wechselt zum
    /// Menü daneben: vom Ordner zum Konto, von der Mail zu den Spalten.
    fn menu_key(
        &mut self,
        window: window::Id,
        key: &Key,
        modifiers: Modifiers,
    ) -> Option<Task<Message>> {
        let context = is_menu_key(key, modifiers);
        if !context && key.as_ref() != Key::Named(Named::F10) {
            return None;
        }
        // Ein selbst belegtes Kürzel geht vor.
        if modifiers.command() || modifiers.alt() || self.command_for(key, modifiers).is_some() {
            return None;
        }
        match self.windows.get(&window)? {
            WindowKind::Mail => {
                let w = self.mail_windows.get_mut(&window)?;
                let (views, bar) = (w.reader.menu, w.overflow);
                w.reader.menu = context && !views;
                w.reader.files = false;
                w.overflow = !context && !bar;
                Some(Task::none())
            }
            WindowKind::Main => {
                let row = self.row_menu.is_some();
                let folder = self.folder_menu;
                let open = [
                    self.overflow,
                    self.column_menu,
                    self.account_menu.is_some(),
                    self.reader(Pane::Preview).is_some_and(|r| r.menu),
                ];
                let close = self.action_update(ActionMsg::CloseMenus);
                if let Some(r) = self.reader_mut(Pane::Preview) {
                    r.menu = false;
                    r.files = false;
                }
                if !context {
                    self.overflow = !open[0];
                    return Some(close);
                }
                match self.focus {
                    Area::List if row => {
                        self.column_menu = self.settings.appearance.one_line();
                    }
                    Area::List if !open[1] => {
                        return Some(match self.list.selected {
                            Some(id) => self.action_update(ActionMsg::RowMenu(Some(id))),
                            None => close,
                        });
                    }
                    Area::Folders => match folder {
                        Some(source) => self.account_menu = self.source_account(source),
                        None if !open[2] => self.folder_menu = Some(self.list.source),
                        None => {}
                    },
                    Area::Preview if !open[3] => {
                        if let Some(r) = self.reader_mut(Pane::Preview) {
                            r.menu = true;
                        }
                    }
                    _ => {}
                }
                Some(close)
            }
            _ => None,
        }
    }

    /// Konto (Index) zu einem Eintrag der Ordnerleiste; gemeinsame Ordner haben keins.
    fn source_account(&self, source: Source) -> Option<usize> {
        match source {
            Source::Role(index, _) => Some(index),
            Source::Folder(id) => self.settings.accounts.iter().position(|a| {
                self.folders
                    .get(&a.id)
                    .is_some_and(|list| list.iter().any(|f| f.id == id))
            }),
            Source::Shared(_) => None,
        }
    }

    fn main_key(&mut self, key: Key, modifiers: Modifiers) -> Task<Message> {
        let page = virtual_list::page(self.row_height(), self.list.height) as isize;
        match key.as_ref() {
            Key::Named(Named::Tab) => {
                // Ausgeblendete Bereiche (Ordnerleiste, Vorschau bei „Nur Liste“) überspringen.
                let a = &self.settings.appearance;
                let shown = |area: Area| match area {
                    Area::Folders => a.folder_pane.visible(),
                    Area::List => true,
                    Area::Preview => a.reading_pane != franko_core::layout::ReadingPane::Off,
                };
                let next = |area: Area| match (area, modifiers.shift()) {
                    (Area::Folders, false) | (Area::Preview, true) => Area::List,
                    (Area::List, false) | (Area::Folders, true) => Area::Preview,
                    (Area::Preview, false) | (Area::List, true) => Area::Folders,
                };
                let mut area = next(self.focus);
                while !shown(area) {
                    area = next(area);
                }
                self.focus = area;
                Task::none()
            }
            Key::Named(Named::ArrowDown | Named::ArrowUp) => {
                let delta = if key == Key::Named(Named::ArrowDown) {
                    1
                } else {
                    -1
                };
                match self.focus {
                    Area::List => self.move_selection(delta),
                    Area::Folders => {
                        let order = self.source_order();
                        let current = order.iter().position(|s| *s == self.list.source);
                        let next = match current {
                            Some(i) => i.saturating_add_signed(delta).min(order.len() - 1),
                            None => 0,
                        };
                        match order.get(next) {
                            Some(source) if *source != self.list.source => {
                                self.select_source(*source)
                            }
                            _ => Task::none(),
                        }
                    }
                    Area::Preview => operation::scroll_by(
                        mail_view::scroll_id(Pane::Preview),
                        AbsoluteOffset {
                            x: 0.0,
                            y: 48.0 * delta as f32,
                        },
                    ),
                }
            }
            Key::Named(Named::PageDown) if self.focus == Area::List => self.move_selection(page),
            Key::Named(Named::PageUp) if self.focus == Area::List => self.move_selection(-page),
            Key::Named(Named::Home) if self.focus == Area::List => {
                self.move_selection(isize::MIN / 2)
            }
            Key::Named(Named::End) if self.focus == Area::List => {
                self.move_selection(isize::MAX / 2)
            }
            Key::Named(Named::Enter) => match self.list.selected {
                Some(id) => self.open_mail_window(id),
                None => Task::none(),
            },
            Key::Named(n @ (Named::ArrowRight | Named::ArrowLeft))
                if self.focus == Area::Folders =>
            {
                self.fold_source(n == Named::ArrowLeft)
            }
            Key::Named(Named::ArrowRight) if self.focus == Area::List => match self.list.selected {
                Some(key) if reader::is_thread(key) => self.toggle_thread(key, Some(true)),
                _ => Task::none(),
            },
            Key::Named(Named::ArrowLeft) if self.focus == Area::List => {
                let Some(selected) = self.list.selected else {
                    return Task::none();
                };
                match self.list.parent_of(selected) {
                    Some(key) => {
                        let collapse = self.toggle_thread(key, Some(false));
                        Task::batch([collapse, self.select_message(key)])
                    }
                    None if reader::is_thread(selected) => {
                        self.toggle_thread(selected, Some(false))
                    }
                    None => Task::none(),
                }
            }
            Key::Named(Named::Escape)
                if self.folder_menu.is_some() || self.account_menu.is_some() =>
            {
                self.folder_menu = None;
                self.account_menu = None;
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn mail_window_key(&mut self, window: window::Id, key: Key) -> Task<Message> {
        match key.as_ref() {
            Key::Named(Named::ArrowDown) => self.window_step(window, 1),
            Key::Named(Named::ArrowUp) => self.window_step(window, -1),
            Key::Named(Named::Escape) => window::close(window),
            _ => Task::none(),
        }
    }

    /// Schlüsselablage offen: Mails, die vorher ohne sie geöffnet wurden, neu laden.
    fn crypto_ready(&mut self, result: Result<crate::crypto::Crypto, String>) -> Task<Message> {
        match result {
            Ok(crypto) => self.crypto = Some(crypto),
            Err(e) => {
                tracing::warn!(error = %e, "Schlüsselablage nicht geöffnet");
                return Task::none();
            }
        }
        // Verweise im Adressbuch nachziehen (Schlüssel aus Mails, Aktualisierungen).
        self.contacts_sync_keys();
        let mut panes = Vec::new();
        if let Some(r) = self.reader(Pane::Preview) {
            panes.push((Pane::Preview, r));
        }
        for (window, w) in &self.mail_windows {
            panes.push((Pane::Window(*window), &w.reader));
        }
        let reload: Vec<(Pane, i64)> = panes
            .into_iter()
            .filter(|(_, r)| {
                r.loaded()
                    .is_some_and(|l| l.crypt == crate::crypto::Crypt::Unavailable)
            })
            .map(|(pane, r)| (pane, r.id))
            .collect();
        Task::batch(
            reload
                .into_iter()
                .map(|(pane, id)| self.load_reader(pane, id)),
        )
    }

    fn secrets_ready(&mut self, ready: SecretsReady) -> Task<Message> {
        let memory = ready.store.kind() == StoreKind::Memory;
        self.secrets = Some(ready.store);
        if !memory {
            return self.start_engines();
        }
        self.secrets_note = Some("Kein Schlüsselbund – Passwörter gelten nur bis zum Beenden.");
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
            app_password: None,
        });
        self.open_window(passwords_window_settings(), WindowKind::Passwords)
            .1
    }

    fn wizard_update(&mut self, msg: WizardMessage) -> Task<Message> {
        let Some(w) = self.wizard.as_mut() else {
            return Task::none();
        };
        match msg {
            WizardMessage::Next => {
                w.problems = w.check_start();
                if !w.problems.is_empty() {
                    return Task::none();
                }
                w.step = wizard::Step::Searching;
                return Task::perform(wizard::discover(w.address.trim().to_owned()), |p| {
                    Message::Wizard(WizardMessage::Discovered(p))
                });
            }
            WizardMessage::Manual => {
                w.step = wizard::Step::Servers;
                w.problems.clear();
            }
            WizardMessage::Discovered(proposal) => {
                // Inzwischen „Manuell einrichten“ gewählt: das Formular nicht überschreiben.
                if w.step == wizard::Step::Searching {
                    w.apply_proposal(proposal.map(|p| *p));
                }
            }
            WizardMessage::UseCert(protocol, on) => w.set_use_cert(protocol, on),
            WizardMessage::Untrust(protocol, index) => w.untrust(protocol, index),
            WizardMessage::ChooseFile(protocol, key) => {
                let title = if key {
                    tr("Schlüsseldatei wählen")
                } else {
                    tr("Client-Zertifikat wählen")
                };
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title(title)
                            .add_filter(
                                tr("Zertifikate und Schlüssel"),
                                &["p12", "pfx", "pem", "crt", "key"],
                            )
                            .add_filter(tr("Alle Dateien"), &["*"])
                            .pick_file()
                            .await
                            .map(|f| f.path().to_path_buf())
                    },
                    move |path| Message::Wizard(WizardMessage::FileChosen(protocol, key, path)),
                );
            }
            WizardMessage::FileChosen(protocol, key, path) => {
                if let Some(path) = path {
                    let field = if key {
                        wizard::Field::KeyPath(protocol)
                    } else {
                        wizard::Field::CertPath(protocol)
                    };
                    w.edit(field, path.display().to_string());
                }
            }
            WizardMessage::SignIn => {
                let provider = w.provider();
                if let Err(e) = provider.check() {
                    w.sign_in = wizard::SignIn::Failed(e.to_string());
                    return Task::none();
                }
                w.sign_in = wizard::SignIn::Waiting;
                return Task::perform(
                    wizard::sign_in(provider, w.address.trim().to_owned()),
                    |r| Message::Wizard(WizardMessage::SignedIn(r)),
                );
            }
            WizardMessage::SignedIn(result) => w.signed_in_with(result),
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
                let jobs = w.begin_test(&[Protocol::Imap, Protocol::Smtp]);
                return run_tests(jobs, self.secrets.clone());
            }
            WizardMessage::TestDone(protocol, outcome) => w.apply_outcome(protocol, outcome),
            WizardMessage::TrustCertificate => {
                let retest = w.trust_current();
                let jobs = w.begin_test(&retest);
                return run_tests(jobs, self.secrets.clone());
            }
            WizardMessage::RejectCertificate => w.reject_current(),
            WizardMessage::Finish => {
                w.problems = w.check_ready();
                if !w.problems.is_empty() {
                    return Task::none();
                }
                let Some(store) = self.secrets.clone() else {
                    w.problems = vec![tr(KEYRING_BUSY).into()];
                    return Task::none();
                };
                let color = self
                    .settings
                    .next_account_color(self.tokens.color.accounts.len());
                let id = match &w.editing {
                    Some(existing) => existing.id.clone(),
                    None => new_account_id(),
                };
                let data_dir = self.cert_dir();
                let Some(w) = self.wizard.as_mut() else {
                    return Task::none();
                };
                match w.build(id, color) {
                    Err(problems) => w.problems = problems,
                    Ok(account) => {
                        w.saving = true;
                        let job = w.persist_job(account);
                        return Task::perform(wizard::persist(store, job, data_dir), |r| {
                            Message::Wizard(WizardMessage::Saved(r))
                        });
                    }
                }
            }
            WizardMessage::Saved(Ok(account)) => {
                let editing = w.editing.is_some();
                let account = *account;
                let id = account.id.clone();
                tracing::info!(konto = %id, geaendert = editing, "Konto gespeichert");
                self.settings.upsert_account(account);
                self.save_settings();
                self.wizard = None;
                let close = self.close_window(WindowKind::AccountWizard);
                if editing {
                    // Neue Server bzw. Zugangsdaten: Engine neu starten.
                    self.sync_status.remove(&id);
                    return Task::batch([close, self.stop_engine(id, system::AfterStop::Restart)]);
                }
                return Task::batch([close, self.start_engines(), self.ensure_source()]);
            }
            WizardMessage::Saved(Err(e)) => {
                w.saving = false;
                w.problems = vec![e];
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
            .filter(|id| {
                !self.engines.contains_key(id)
                    && !self.starting.contains(id)
                    && !self.clearing.contains(id)
                    && !self.after_stop.contains_key(id)
            })
            .collect();
        let accounts: Vec<_> = ids
            .into_iter()
            .filter_map(|id| self.settings.accounts.iter().find(|a| a.id == id).cloned())
            .collect();
        Task::batch(accounts.into_iter().map(|account| {
            let id = account.id.clone();
            self.starting.insert(id.clone());
            Task::perform(
                crate::access::load(secrets.clone(), account, Protocol::Imap),
                move |r| Message::AccessLoaded(id.clone(), r),
            )
        }))
    }

    fn access_loaded(
        &mut self,
        account: AccountId,
        result: Result<crate::access::Access, crate::access::Missing>,
    ) -> Task<Message> {
        use crate::access::Missing;
        let access = match result {
            Ok(access) => access,
            Err(missing) => {
                self.starting.remove(&account);
                let status = match missing {
                    Missing::Password => SyncStatus::NoPassword,
                    Missing::Authorization(e) => {
                        tracing::warn!(error = %e, "OAuth2: Anmeldung im Browser nötig");
                        SyncStatus::SignIn
                    }
                    Missing::Failed(e) => {
                        tracing::error!(error = %e, "Zugangsdaten nicht gelesen");
                        SyncStatus::NoAccess(e)
                    }
                };
                self.sync_status.insert(account, status);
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
        let mut cfg = EngineConfig::new(acc, access.secret.clone(), store);
        cfg.imap = crate::access::imap_config(&acc.imap, &access);
        if let Some(tokens) = access.tokens {
            cfg = cfg.with_tokens(tokens);
        }
        engines::engine_task(cfg)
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
                match self.after_stop.remove(&account) {
                    Some(then) => self.engine_stopped(account, then),
                    None => Task::none(),
                }
            }
            SyncUpdate::Event(event) => {
                if matches!(
                    event,
                    Event::Idle
                        | Event::Connecting
                        | Event::Offline { .. }
                        | Event::NeedsAttention(_)
                ) {
                    // Fertig oder neue Verbindung: was vorher lief, ist vorbei.
                    self.activity.remove(&account);
                }
                let status = match event {
                    Event::Activity(activity) => {
                        if self.sync_status.get(&account) == Some(&SyncStatus::Connecting) {
                            self.sync_status
                                .insert(account.clone(), SyncStatus::Syncing);
                        }
                        if activity == Activity::Waiting {
                            self.activity.remove(&account);
                        } else {
                            self.activity.insert(account, activity);
                        }
                        return Task::none();
                    }
                    Event::Connecting => SyncStatus::Connecting,
                    Event::Online(mode) => {
                        let wake = self.outbox_online(account.clone());
                        self.sync_status
                            .insert(account.clone(), SyncStatus::Online(mode));
                        return wake;
                    }
                    Event::Offline { reason, retry_in } => SyncStatus::Offline { reason, retry_in },
                    Event::NeedsAttention(Attention::AuthRejected(_)) => SyncStatus::AuthRejected,
                    Event::NeedsAttention(Attention::Untrusted(_)) => SyncStatus::Untrusted,
                    Event::FoldersChanged => return self.load_folders(account),
                    Event::Idle => {
                        self.last_synced = Some(self.now().strftime("%H:%M").to_string());
                        return Task::batch([self.load_folders(account), self.start_indexing()]);
                    }
                    Event::Features(features) => {
                        self.features.insert(account.clone(), features);
                        // Zustimmung schon gegeben: Ziele nachholen, die offline gewählt wurden.
                        return match self.settings.accounts.iter().position(|a| a.id == account) {
                            Some(i) => self.mark_targets(i),
                            None => Task::none(),
                        };
                    }
                    Event::FolderSynced(folder) => {
                        let mut tasks = vec![
                            self.check_new_mail(&account, folder),
                            self.load_folders(account),
                            self.start_indexing(),
                        ];
                        if self.list.folders.contains(&folder) || self.list.own.contains(&folder) {
                            tasks.push(self.reload_list(false));
                        }
                        return Task::batch(tasks);
                    }
                    Event::BodyLoaded(folder, uid) => {
                        return Task::batch([
                            self.body_arrived(folder, uid, true),
                            self.start_indexing(),
                        ]);
                    }
                    Event::BodyMissing(folder, uid) => {
                        return self.body_arrived(folder, uid, false);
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
            app_password: franko_core::account::app_password_page(
                &acc.imap.host,
                acc.address().unwrap_or_default(),
            ),
        });
        if let Some(raise) = self.raise_window(WindowKind::Passwords, passwords_window_settings()) {
            return raise;
        }
        self.open_window(passwords_window_settings(), WindowKind::Passwords)
            .1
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
        let content = self.window_view(window);
        // Nebenfenster bekommen oben die schlanke Leiste, das Hauptfenster hat die Knöpfe in
        // der Aktionsleiste.
        let content = match self.chrome(window) {
            Some(chrome) if matches!(self.window_kind(window), Some(k) if k != WindowKind::Main) => {
                iced::widget::column![
                    ui::window_bar::bar(
                        &self.ui(),
                        self.title(window),
                        chrome.maximized,
                        move |c| { Message::Window(window, c) }
                    ),
                    content
                ]
                .into()
            }
            _ => content,
        };
        let frame = self.window_frame(window);
        ui::focus::root(
            window,
            ui::window_bar::resize_edges(content, frame, move |d| {
                Message::Window(window, ui::window_bar::WindowCmd::Resize(d))
            }),
        )
    }

    fn window_view(&self, window: window::Id) -> Element<'_, Message> {
        if let Some(c) = self.composers.get(&window) {
            return self.compose_view(window, c);
        }
        match self.window_kind(window) {
            Some(WindowKind::Settings) => ui::settings_window::view(
                self.ui(),
                &self.settings,
                self.settings_page,
                self.roles_context(),
            ),
            Some(WindowKind::AccountWizard) => match &self.wizard {
                Some(w) => ui::account_window::view(self.ui(), w),
                None => iced::widget::space().into(),
            },
            Some(WindowKind::Passwords) => match &self.passwords {
                Some(prompt) => ui::passwords_window::view(self.ui(), prompt),
                None => iced::widget::space().into(),
            },
            Some(WindowKind::Mail) => self.mail_window_view(window),
            Some(WindowKind::About) => ui::about_window::view(self.ui(), &self.about),
            Some(WindowKind::Main) => self.main_view(),
            // Verfassen-Fenster nach dem Senden (schließt gleich) und Fenster, die Franko nicht
            // kennt: nichts. Nie die Hauptansicht – ihre HTML-Vorschau würde Breite und sichtbare
            // Kacheln der echten Vorschau überschreiben.
            Some(WindowKind::Compose) | None => iced::widget::space().into(),
        }
    }

    /// Inhalt des Hauptfensters.
    pub fn main_view(&self) -> Element<'_, Message> {
        ui::main_window::view(
            self.ui(),
            ui::main_window::MainData {
                accounts: &self.settings.accounts,
                note: self.secrets_note.map(|n| tr(n).to_owned()).or_else(|| {
                    self.cache_error
                        .as_ref()
                        .map(|e| trf("Cache nicht verfügbar: {error}", &[("error", e)]))
                }),
                folders: &self.folders,
                status: &self.sync_status,
                features: &self.features,
                list: &self.list,
                title: self.list_title(),
                preview: self.preview.as_ref(),
                conversation: self.conversation.as_ref(),
                folder_menu: self.folder_menu,
                account_menu: self.account_menu,
                roles: &self.roles,
                shared: self.shared_view(),
                folder_names: &self.folder_names,
                labels: self.list_labels(),
                threads_on: self.folder_menu.is_some_and(|s| self.threads_on(s)),
                folder_account: &self.folder_account,
                now: self.now(),
                monospace: self.settings.reading.monospace,
                buttons: self
                    .settings
                    .toolbar
                    .visible()
                    .map(|(i, b)| (i, b, self.button_state(b)))
                    .collect(),
                junk: self.viewing_junk(),
                keymap: &self.keymap,
                toast: self.toast.as_ref(),
                update: self.update.as_ref(),
                packaged: self.packaged,
                confirm: self.confirm.as_ref(),
                row_menu: self.row_menu,
                text_menu: self.text_menu.as_ref(),
                folder_form: self.folder_form.as_ref(),
                overflow: self.overflow,
                drag: &self.drag,
                selected_count: self.selected_count(),
                width: self.main_width,
                pane_widths: self.pane_widths(),
                layout: self.layout(),
                search: &self.search,
                outbox: &self.outbox,
                show_outbox: self.show_outbox,
                account_gap: self.settings.appearance.account_gap,
                status_bar: self.status_entries(),
                status_idle: crate::status::idle_text(self.last_synced.as_deref()),
                contacts: Some(&self.contacts.book),
                chrome: self
                    .window_of(WindowKind::Main)
                    .and_then(|id| self.chrome(id)),
            },
        )
    }

    /// Einträge der Statusleiste.
    pub fn status_entries(&self) -> Vec<crate::status::Entry> {
        let folder_name = |id: FolderId| {
            self.folders
                .values()
                .flatten()
                .find(|f| f.id == id)
                .map(Folder::display_name)
        };
        let sending = self.outbox.iter().filter(|o| o.sending).count();
        crate::status::entries(
            &self.settings.accounts,
            &self.sync_status,
            &self.activity,
            &folder_name,
            sending,
        )
    }

    /// Zahl der ausgewählten Mails (Konversationen zählen mit ihren Mails).
    pub fn selected_count(&self) -> usize {
        let keys = self.list.selection();
        if keys.len() <= 1 {
            return keys.len();
        }
        self.list.mails_of(&keys).len()
    }

    /// Was die Einstellungsseite „Sonderordner“ des gewählten Kontos braucht.
    fn roles_context(&self) -> ui::roles_page::Context<'_> {
        let base = ui::roles_page::Context {
            system: ui::system_pages::Context {
                flatpak: self.flatpak,
                tray: self
                    .desktop
                    .then_some(self.tray_available && self.tray.is_some()),
                capture: self.capture,
                locations: &self.locations,
                clearing: &self.clearing,
                removing: self.removing.as_ref(),
                rename: self.rename.as_ref(),
                unsubscribed: match self.settings_page {
                    ui::settings_window::Page::Account(i) => {
                        self.settings.accounts.get(i).map_or((0, 0), |a| {
                            self.optional_folders(&a.id)
                                .fold((0, 0), |(missing, all), f| {
                                    (missing + usize::from(!f.info.subscribed), all + 1)
                                })
                        })
                    }
                    _ => (0, 0),
                },
            },
            contacts: Some(&self.contacts),
            signatures: Some(&self.signature_editor),
            keys: Some(ui::keys_page::Context {
                crypto: self.crypto.as_ref(),
                page: &self.keys,
                keyring: self.has_keyring(),
            }),
            spell_languages: &self.spell.languages,
            spell: Some(&self.spell),
            identity_removed: self.identity_removed.as_ref(),
            ..ui::roles_page::Context::default()
        };
        if self.settings_page == ui::settings_window::Page::Toolbar {
            return ui::roles_page::Context {
                toolbar: Some(ui::toolbar_page::Context {
                    folders: &self.folders,
                    open: self.toolbar_open,
                    icon_search: &self.icon_search,
                }),
                ..base
            };
        }
        let ui::settings_window::Page::Folders(i) = self.settings_page else {
            return base;
        };
        let Some(account) = self.settings.accounts.get(i) else {
            return base;
        };
        ui::roles_page::Context {
            roles: self.roles.get(&account.id),
            folders: self.folders.get(&account.id).map(Vec::as_slice),
            mark_supported: self.features.get(&account.id).map(|f| f.mark_special_use),
            assign: Some(&self.assign),
            ..base
        }
    }

    /// Inhalt eines Mail-Fensters.
    pub fn mail_window_view(&self, window: window::Id) -> Element<'_, Message> {
        let Some(w) = self.mail_windows.get(&window) else {
            return iced::widget::space().into();
        };
        let ui = self.ui();
        let account = w
            .reader
            .summary
            .as_ref()
            .and_then(|s| self.folder_account.get(&s.folder))
            .and_then(|i| self.settings.accounts.get(*i))
            .map(|a| {
                (
                    a.display_name.as_str(),
                    main_window::account_color(ui, a.color),
                )
            });
        let nav = (w.neighbour(-1).is_some(), w.neighbour(1).is_some());
        let shown = w
            .reader
            .summary
            .as_ref()
            .and_then(|s| self.folder_by_id(s.shown_folder()));
        let junk = shown.is_some_and(|(a, f)| {
            self.roles
                .get(a)
                .is_some_and(|r| r.role_of(f) == Role::Junk)
        });
        // Verschiebe-Knöpfe gelten für das Konto der Mail im Fenster, nicht für die Auswahl.
        let accounts: BTreeSet<AccountId> = shown.map(|(a, _)| a.clone()).into_iter().collect();
        let bar = main_window::window_bar(
            ui,
            main_window::WindowBar {
                window,
                id: w.reader.id,
                keys: &self.keymap,
                junk,
                buttons: self
                    .settings
                    .toolbar
                    .visible()
                    .map(|(i, b)| (i, b, self.button_state_for(b, &accounts)))
                    .collect(),
                width: w.width,
                overflow: w.overflow,
            },
        );
        iced::widget::container(iced::widget::column![
            bar,
            ui.hline(),
            mail_view::view(
                ui,
                &w.reader,
                mail_view::MailCtx {
                    account,
                    now: self.now(),
                    nav: Some(nav),
                    monospace: self.settings.reading.monospace,
                    needles: &[],
                    contacts: Some(&self.contacts.book),
                    menu: self.text_menu.as_ref(),
                },
                Pane::Window(window),
            )
        ])
        .style(ui::style::surface(ui.p.background, ui.p.text))
        .into()
    }

    pub fn title(&self, window: window::Id) -> String {
        if let Some(c) = self.composers.get(&window) {
            let subject = c.draft.subject.trim();
            return if subject.is_empty() {
                tr("Neue Mail – Franko").to_owned()
            } else {
                format!("{subject} – Franko")
            };
        }
        match self.window_kind(window) {
            Some(WindowKind::Settings) => tr("Einstellungen – Franko").to_owned(),
            Some(WindowKind::AccountWizard) => tr("Konto hinzufügen – Franko").to_owned(),
            Some(WindowKind::Passwords) => tr("Passwort – Franko").to_owned(),
            Some(WindowKind::About) => tr("Über Franko").to_owned(),
            Some(WindowKind::Mail) => {
                let subject = self
                    .mail_windows
                    .get(&window)
                    .and_then(|w| {
                        w.reader
                            .loaded()
                            .and_then(|l| l.mail.subject.clone())
                            .or_else(|| w.reader.summary.as_ref().map(|s| s.subject_text.clone()))
                    })
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| tr("(kein Betreff)").to_owned());
                format!("{subject} – Franko")
            }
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
            window::close_requests().map(Message::CloseRequested),
            iced::event::listen_with(key_event),
        ];
        if !self.first_frame_seen {
            subs.push(window::frames().map(|_| Message::Frame));
        }
        if self.desktop {
            subs.push(
                Subscription::run(crate::desktop::events)
                    .map(|e| Message::System(SystemMsg::Desktop(e))),
            );
            if let CacheLocation::Disk { data, .. } = &self.cache {
                subs.push(
                    Subscription::run_with(data.clone(), crate::instance::links)
                        .map(Message::OpenLink),
                );
            }
        }
        if self.drag.pressed().is_some() {
            subs.push(iced::event::listen_with(pointer_event));
        }
        // Fremde Schlüssel aktualisieren: alle zehn Minuten nach Fälligem sehen; abgerufen wird
        // einzeln, jeder Schlüssel etwa einmal pro Woche (Termine in der Schlüsselablage).
        if self.desktop
            && self.crypto.is_some()
            && self.settings.crypto.refresh
            && !self.settings.crypto.directories.is_empty()
        {
            subs.push(
                iced::time::every(std::time::Duration::from_secs(600)).map(|_| Message::KeyRefresh),
            );
        }
        Subscription::batch(subs)
    }
}

/// Taste für das Kontextmenü: Menütaste oder Shift+F10.
pub(crate) fn is_menu_key(key: &Key, modifiers: Modifiers) -> bool {
    match key.as_ref() {
        Key::Named(Named::ContextMenu) => true,
        Key::Named(Named::F10) => modifiers == Modifiers::SHIFT,
        _ => false,
    }
}

/// Tasten, die kein Widget verbraucht hat, mit dem Fenster, in dem sie gedrückt wurden.
/// Unter Linux die Primärauswahl setzen (Einfügen mit der mittleren Maustaste); anderswo nichts.
pub(crate) fn copy_primary(text: String) -> Task<Message> {
    if cfg!(target_os = "linux") {
        iced::clipboard::write_primary(text)
    } else {
        Task::none()
    }
}

fn key_event(
    event: iced::Event,
    status: iced::event::Status,
    window: window::Id,
) -> Option<Message> {
    match (event, status) {
        (
            iced::Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Backspace),
                modifiers,
                ..
            }),
            status,
        ) => Some(Message::Backspace(
            window,
            status == iced::event::Status::Captured,
            modifiers,
        )),
        (
            iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }),
            iced::event::Status::Ignored,
        ) => Some(Message::Key(window, key, modifiers)),
        // Esc auch aus dem Suchfeld (das Feld verbraucht die Taste sonst still).
        (
            iced::Event::Keyboard(keyboard::Event::KeyPressed {
                key: key @ Key::Named(Named::Escape),
                modifiers,
                ..
            }),
            _,
        ) => Some(Message::Key(window, key, modifiers)),
        (iced::Event::Window(window::Event::Rescaled(scale)), _) => {
            Some(Message::ScaleFactor(scale))
        }
        (iced::Event::Window(window::Event::Resized(size)), _) => {
            Some(Message::Resized(window, size))
        }
        (iced::Event::Window(window::Event::Moved(at)), _) => Some(Message::Moved(window, at)),
        (iced::Event::Window(window::Event::FileDropped(path)), _) => {
            Some(Message::FileDropped(window, path))
        }
        (iced::Event::Keyboard(keyboard::Event::ModifiersChanged(m)), _) => {
            Some(Message::Modifiers(m))
        }
        // Gedrückt/losgelassen auch über Knöpfen (Ordner im Baum ziehen, Ablegen).
        (iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)), _) => {
            Some(Message::Action(ActionMsg::Drag(DragMsg::Pressed)))
        }
        (iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)), _) => {
            Some(Message::Action(ActionMsg::Drag(DragMsg::Released)))
        }
        _ => None,
    }
}

/// Zeigerbewegung, solange gedrückt ist (Drag & Drop).
fn pointer_event(
    event: iced::Event,
    _status: iced::event::Status,
    _window: window::Id,
) -> Option<Message> {
    match event {
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => Some(Message::Action(
            ActionMsg::Drag(DragMsg::Moved(position.x, position.y)),
        )),
        _ => None,
    }
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Dateidialog „Speichern unter“, danach [`Message::WriteFiles`].
fn save_dialog(pane: Pane, mail: Arc<Loaded>, what: SaveWhat, name: String) -> Task<Message> {
    Task::perform(
        rfd::AsyncFileDialog::new().set_file_name(name).save_file(),
        move |file| match file {
            Some(file) => Message::WriteFiles(pane, mail.clone(), what, file.path().to_path_buf()),
            None => Message::Noop,
        },
    )
}

/// Schreibt Anhänge oder die Rohmail; liefert die Meldung für die Statuszeile.
fn write_files(mail: &Loaded, what: SaveWhat, path: &std::path::Path) -> Result<String, String> {
    match what {
        SaveWhat::Attachment(i) => {
            let a = mail
                .mail
                .attachments
                .get(i)
                .ok_or_else(|| tr("Anhang fehlt").to_owned())?;
            reader::save_attachment(a, path).map_err(|e| e.to_string())?;
            Ok(trf("Gespeichert: {path}", &[("path", &path.display())]))
        }
        SaveWhat::All => {
            let paths =
                reader::save_all(&mail.mail.attachments, path).map_err(|e| e.to_string())?;
            Ok(if paths.len() == 1 {
                trf(
                    "1 Anhang gespeichert in {path}",
                    &[("path", &path.display())],
                )
            } else {
                trf(
                    "{n} Anhänge gespeichert in {path}",
                    &[("n", &paths.len()), ("path", &path.display())],
                )
            })
        }
        SaveWhat::Source => {
            std::fs::write(path, &mail.raw).map_err(|e| e.to_string())?;
            Ok(trf("Gespeichert: {path}", &[("path", &path.display())]))
        }
    }
}

/// Anfangsgröße des Einstellungsfensters.
pub const SETTINGS_WINDOW_SIZE: Size = Size::new(1180.0, 820.0);

fn settings_window_settings() -> window::Settings {
    window::Settings {
        // So breit, dass die breiteste Seite (Tastenkürzel) ohne Abschneiden passt, und so hoch,
        // dass die Navigation mit einem Konto samt Hilfe und „Über Franko“ ganz zu sehen ist.
        size: SETTINGS_WINDOW_SIZE,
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

fn mail_window_settings() -> window::Settings {
    window::Settings {
        size: Size::new(900.0, 820.0),
        min_size: Some(Size::new(520.0, 400.0)),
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
fn run_tests(
    jobs: Vec<wizard::TestJob>,
    secrets: Option<Arc<dyn franko_secrets::SecretStore>>,
) -> Task<Message> {
    Task::batch(jobs.into_iter().map(|job| {
        let protocol = job.protocol;
        Task::perform(wizard::run_job(job, secrets.clone()), move |outcome| {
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
