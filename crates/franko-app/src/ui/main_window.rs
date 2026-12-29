//! Hauptfenster: Ordnerleiste, Aktionsleiste, Liste, Vorschau.
//!
//! Layout nach `docs/design/screens/franko-hauptfenster-hell.png`. Ordnerleiste mit gemeinsamen
//! Ansichten und je Konto dem Ordnerbaum (M03); Auswahl lädt die virtualisierte Liste, die
//! ausgewählte Mail steht in der Vorschau (M04). Die Bereiche tragen feste Widget-IDs, damit
//! Tests sie finden.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use franko_core::account::{Account, AccountId};
use franko_core::buttons::MoveButton;
use franko_core::i18n::{number, tr, trf};
use franko_core::keys::{Command, Keymap};
use franko_core::layout::{AccountGap, Column, FolderPane, ReadingPane};
use franko_store::{Folder, FolderId, MessageSummary, SortKey};
use iced::widget::{
    Space, button, column, container, mouse_area, opaque, pick_list, pin, row, scrollable, stack,
    text_input,
};
use iced::{Alignment, Element, Length, Point, mouse};
use jiff::ZonedDateTime;

use super::menu_button::ContextMenu;
use super::resizable::{PaneEdge, Resizable};
use super::{Ui, mail_view, style, virtual_list};
use crate::actions::{Verb, message_count};
use crate::app::{
    ALL_ACCOUNTS, AccountChoice, ActionMsg, CANCEL, Confirm, DragMsg, FolderForm, FolderVerb,
    Message, OutboxMsg, PERIODS, Pane, RoleMsg, SCOPES, SearchMsg, SearchState, ThreadMsg, Toast,
    UNDO,
};
use crate::compose::Kind;
use crate::dates;
use crate::drag::Drag;
use crate::folders::{self, AccountRoles, Role, TreeItem};
use crate::icons::Icon;
use crate::reader::{Conversation, Filter, ListState, Reader, Source, ThreadEntry, is_thread};
use crate::sync::SyncStatus;

/// Text der leeren Liste (auch für Tests).
pub const EMPTY_LIST_TEXT: &str = "Keine Nachrichten";

/// Aktionsleiste und Menüs (auch für Tests).
pub const NEW_MAIL: &str = "Neu";
/// Hinweis in der Statusleiste, wenn eine neue Version erschienen ist (M15).
pub const UPDATE_AVAILABLE: &str = "Franko {version} ist erschienen";
/// Derselbe Hinweis, wenn Franko als deb oder rpm installiert ist.
pub const UPDATE_PACKAGED: &str =
    "Franko {version} ist erschienen – aktualisiere über deine Paketverwaltung";
pub const REPLY: &str = "Antworten";
pub const REPLY_ALL: &str = "Allen antworten";
pub const FORWARD: &str = "Weiterleiten";
pub const ARCHIVE: &str = "Archivieren";
pub const SPAM: &str = "Spam";
pub const NOT_SPAM: &str = "Kein Spam";
pub const DELETE: &str = "Löschen";
pub const DELETE_FOREVER: &str = "Endgültig löschen";
pub const TOGGLE_SEEN: &str = "Gelesen umschalten";
pub const TOGGLE_FLAG: &str = "Markieren";
pub const MORE: &str = "Weitere Aktionen";
pub const SEARCH: &str = "Suchen";
pub const OUTBOX: &str = "Postausgang";
pub const OUTBOX_SEND_NOW: &str = "Jetzt senden";
pub const OUTBOX_EDIT: &str = "Bearbeiten";
pub const OUTBOX_DELETE: &str = "Löschen";
/// Ordner-Kontextmenü.
pub const MENU_NEW_SUBFOLDER: &str = "Neuer Unterordner …";
pub const MENU_RENAME: &str = "Umbenennen …";
pub const MENU_DELETE_FOLDER: &str = "Ordner löschen …";
pub const MENU_SUBSCRIBE: &str = "Abonnieren";
pub const MENU_UNSUBSCRIBE: &str = "Abbestellen";
/// Symbol neben der Zahl der Nachrichten sowie Menü von Ordner und Konto.
pub const REFRESH: &str = "Senden und empfangen";
/// Kennung des Knopfs neben der Zahl der Nachrichten.
pub const REFRESH_BUTTON: &str = "refresh";
pub const MENU_ALL_SEEN: &str = "Alle als gelesen markieren";
pub const MENU_EMPTY: &str = "Leeren …";
pub const FORM_CREATE: &str = "Anlegen";
pub const FORM_RENAME: &str = "Umbenennen";
/// „…“-Menü: Ordnerleiste (F9) und Einstellungen.
pub const SHOW_FOLDERS: &str = "Ordnerleiste einblenden";
pub const HIDE_FOLDERS: &str = "Ordnerleiste ausblenden";
pub const SETTINGS: &str = "Einstellungen";
/// Einträge unten in der Navigation der Einstellungen.
pub const HELP: &str = "Hilfe";
pub const ABOUT: &str = "Über Franko";

/// Vorschau bei Mehrfachauswahl.
pub fn selected_label(n: usize) -> String {
    trf("{count} ausgewählt", &[("count", &message_count(n))])
}

/// Tooltip mit Tastenkürzel: „Archivieren (A)“; `label` ist deutsch und wird übersetzt.
pub fn with_key(label: &'static str, keymap: &Keymap, command: Command) -> String {
    let label = tr(label);
    match keymap.shortcut(command) {
        Some(s) => format!("{label} ({s})"),
        None => label.to_owned(),
    }
}

/// Widget-IDs der Bereiche.
pub mod ids {
    pub const FOLDER_PANE: &str = "ordnerleiste";
    pub const TOOLBAR: &str = "aktionsleiste";
    pub const LIST: &str = "liste";
    /// Das `scrollable` der Nachrichtenliste.
    pub const LIST_SCROLL: &str = "liste-zeilen";
    pub const PREVIEW: &str = "vorschau";
    /// Suchfeld in der Aktionsleiste.
    pub const SEARCH: &str = "suchfeld";
    /// Knopf „…“ der Aktionsleiste.
    pub const MORE: &str = "mehr";
}

/// Suche (M09): Überschrift, leere Trefferliste, Chip, Kennzeichen und Hinweise.
pub const SEARCH_TITLE: &str = "Suchergebnisse";
pub const NO_HITS: &str = "Keine Treffer";
pub const FILTER_WITH_ATTACHMENTS: &str = "Mit Anhang";
pub const SERVER_HIT: &str = "Vom Server gefunden";
pub const SERVER_RUNNING: &str = "Server wird durchsucht …";
pub const END_SEARCH: &str = "Suche beenden (Esc)";

/// Beschriftung des Knopfs „Konto hinzufügen“ (Tooltip, Tests).
pub const ADD_ACCOUNT: &str = "Konto hinzufügen";

/// Beschriftung des Knopfs bei abgelehnter Anmeldung (Tests).
pub const ENTER_PASSWORD: &str = "Passwort eingeben";
pub const SIGN_IN_AGAIN: &str = "Neu anmelden …";

/// Beschriftungen der Schnellfilter.
pub const FILTER_ALL: &str = "Alle";
pub const FILTER_UNREAD: &str = "Ungelesen";
pub const FILTER_FLAGGED: &str = "Markiert";
pub const FILTER_ATTACHMENTS: &str = "Anhang";

/// Text der leeren Vorschau.
pub const NO_SELECTION: &str = "Keine Nachricht ausgewählt";

/// Kontextmenü einer Ansicht: Konversationen ein/aus (auch für Tests).
pub const MENU_THREADS: &str = "Als Konversationen anzeigen";

/// Kontextmenü eines Kontos.
pub const MENU_SPECIAL_FOLDERS: &str = "Sonderordner …";
pub const MENU_ALL_FOLDERS: &str = "Alle Ordner anzeigen";

/// Tooltip am Ebenen-Symbol einer Rolle mit mehreren Quellordnern.
pub const SEVERAL_SOURCES: &str = "Mehrere Ordner";

/// Markierung eigener Antworten in Konversationen.
pub const SENT_TAG: &str = "Gesendet";

/// „ich“ als eigene Zeile (großgeschrieben).
pub const ME_TITLE: &str = "Ich";

/// Ungelesen-Zahl einer Konversation („2 neu“).
pub fn unread_label(n: usize) -> String {
    trf("{n} neu", &[("n", &n)])
}

/// Was das Hauptfenster anzeigt.
pub struct MainData<'a> {
    pub accounts: &'a [Account],
    /// Eigene Kontakte (Menü der Vorschau).
    pub contacts: Option<&'a franko_core::contacts::AddressBook>,
    /// Hinweis unten in der Ordnerleiste, z. B. „Kein Schlüsselbund“.
    pub note: Option<String>,
    /// Ordner je Konto aus dem Cache.
    pub folders: &'a BTreeMap<AccountId, Vec<Folder>>,
    pub status: &'a BTreeMap<AccountId, SyncStatus>,
    /// Was die Server der Konten können (erst nach dem Verbinden bekannt).
    pub features: &'a std::collections::HashMap<AccountId, franko_imap::sync::Features>,
    pub list: &'a ListState,
    /// Überschrift der Liste (Name der Ansicht).
    pub title: String,
    pub preview: Option<&'a Reader>,
    /// Verlauf einer Konversation (statt `preview`).
    pub conversation: Option<&'a Conversation>,
    /// Ansicht mit offenem Kontextmenü und ob sie Konversationen zeigt.
    pub folder_menu: Option<Source>,
    pub threads_on: bool,
    /// Offenes Kontextmenü eines Kontos (Index).
    pub account_menu: Option<usize>,
    /// Sonderordner-Rollen je Konto.
    pub roles: &'a HashMap<AccountId, AccountRoles>,
    /// Rollen im Bereich „Gemeinsam“ (außer dem Posteingang).
    /// Einträge unter „Gemeinsam“ (leer: Bereich ausgeblendet).
    pub shared: Vec<Role>,
    /// Ordner → Anzeigename (Etikett des Quellordners).
    pub folder_names: &'a HashMap<FolderId, String>,
    /// Liste zeigt das Etikett des Quellordners (Rolle mit mehreren Quellen).
    pub labels: bool,
    /// Ordner → Index des Kontos in `accounts` (Kontostreifen, Konto-Chip).
    pub folder_account: &'a HashMap<FolderId, usize>,
    pub now: ZonedDateTime,
    /// Textmails in fester Zeichenbreite.
    pub monospace: bool,
    /// Sichtbare Verschiebe-Knöpfe: Index in den Einstellungen, Knopf, nutzbar oder warum nicht.
    pub buttons: Vec<(usize, &'a MoveButton, Result<(), String>)>,
    /// Die Liste zeigt Spam: „Kein Spam“ statt „Spam“.
    pub junk: bool,
    pub keymap: &'a Keymap,
    pub toast: Option<&'a Toast>,
    /// Neuere Version erschienen (M15): Hinweis rechts in der Statusleiste.
    pub update: Option<&'a crate::updates::Release>,
    /// Als deb oder rpm installiert: Der Hinweis nennt die Paketverwaltung.
    pub packaged: bool,
    pub confirm: Option<&'a Confirm>,
    pub row_menu: Option<i64>,
    /// Offenes Menü „Kopieren“ in der Vorschau (B11).
    pub text_menu: Option<&'a mail_view::TextMenu>,
    pub folder_form: Option<&'a FolderForm>,
    pub overflow: bool,
    pub drag: &'a Drag,
    /// Zahl der ausgewählten Mails (Vorschau bei Mehrfachauswahl, Drag-Abbild).
    pub selected_count: usize,
    /// Breite des Fensters (Überlauf der Aktionsleiste).
    pub width: f32,
    /// Breiten von Ordnerleiste und Liste (ziehbar, siehe `Franko::pane_widths`).
    pub pane_widths: (f32, f32),
    /// Layout-Varianten (M14).
    pub layout: crate::app::Layout,
    /// Suche (M09).
    pub search: &'a SearchState,
    /// Postausgang (M10); die Liste zeigt ihn statt eines Ordners.
    pub outbox: &'a [franko_store::OutboxSummary],
    pub show_outbox: bool,
    /// Abstand zwischen den Konten in der Ordnerleiste.
    pub account_gap: AccountGap,
    /// Statusleiste: was gerade läuft; leer = nichts, dann `status_idle`.
    pub status_bar: Vec<crate::status::Entry>,
    pub status_idle: String,
    /// Eigene Fensterleiste (ADR 0014); `None` = Leiste des Systems.
    pub chrome: Option<super::window_bar::Chrome>,
}

impl<'a> MainData<'a> {
    fn account_of(&self, folder: FolderId) -> Option<&'a Account> {
        self.folder_account
            .get(&folder)
            .and_then(|i| self.accounts.get(*i))
    }
}

pub use crate::folders::role_title;

/// Sortierung in der Auswahlliste.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortChoice(pub SortKey);

impl fmt::Display for SortChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(tr(match self.0 {
            SortKey::Date => "Datum",
            SortKey::From => "Absender",
            SortKey::Subject => "Betreff",
            SortKey::Size => "Größe",
        }))
    }
}

const SORTS: [SortChoice; 4] = [
    SortChoice(SortKey::Date),
    SortChoice(SortKey::From),
    SortChoice(SortKey::Subject),
    SortChoice(SortKey::Size),
];

pub fn role_icon(role: Role) -> Icon {
    match role {
        Role::Inbox => Icon::Inbox,
        Role::Drafts => Icon::FilePenLine,
        Role::Sent => Icon::Send,
        Role::Archive => Icon::Archive,
        Role::Junk => Icon::ShieldAlert,
        Role::Trash => Icon::Trash2,
        Role::All => Icon::Layers,
        Role::Flagged => Icon::Star,
        Role::Other => Icon::Folder,
    }
}

/// Das ganze Hauptfenster.
///
/// Die Bereiche je Layout (Konzept, „Layout-Varianten“): Ordnerleiste links – sie reicht bis
/// nach oben, die Aktionsleiste steht über Liste und Vorschau; rechts oder ausgeblendet – die
/// Aktionsleiste reicht über die ganze Breite, die Fensterknöpfe bleiben oben rechts. Liste und
/// Vorschau stehen nebeneinander, untereinander oder es gibt nur die Liste.
pub fn view<'a>(ui: Ui<'a>, data: MainData<'a>) -> Element<'a, Message> {
    let layout = &data.layout;
    let bar = toolbar(ui, &data);
    let content: Element<'a, Message> = if data.show_outbox {
        outbox_view(ui, &data)
    } else {
        match layout.reading {
            ReadingPane::Beside => row![
                Resizable::new(
                    list(ui, &data),
                    data.pane_widths.1,
                    |w| Message::PaneWidth(PaneEdge::List, w),
                    Message::PaneWidthDone,
                    ui.p.accent,
                ),
                ui.vline(),
                preview(ui, &data)
            ]
            .height(Length::Fill)
            .into(),
            ReadingPane::Below => column![
                Resizable::new(
                    list(ui, &data),
                    layout.list_height,
                    |h| Message::PaneWidth(PaneEdge::ListHeight, h),
                    Message::PaneWidthDone,
                    ui.p.accent,
                )
                .vertical(),
                ui.hline(),
                preview(ui, &data)
            ]
            .height(Length::Fill)
            .into(),
            ReadingPane::Off => list(ui, &data),
        }
    };
    let folders = |leading: bool| {
        let pane = Resizable::new(
            folder_pane(ui, &data, !leading),
            data.pane_widths.0,
            |w| Message::PaneWidth(PaneEdge::Folders, w),
            Message::PaneWidthDone,
            ui.p.accent,
        );
        if leading { pane.leading() } else { pane }
    };
    let main: Element<'a, Message> = match layout.folders {
        FolderPane::Left => row![
            folders(false),
            ui.vline(),
            column![bar, ui.hline(), content]
        ]
        .height(Length::Fill)
        .into(),
        FolderPane::Right => column![
            bar,
            ui.hline(),
            row![content, ui.vline(), folders(true)].height(Length::Fill)
        ]
        .height(Length::Fill)
        .into(),
        FolderPane::Hidden => column![bar, ui.hline(), content]
            .height(Length::Fill)
            .into(),
    };
    let base: Element<'a, Message> = column![main, ui.hline(), status_bar(ui, &data)].into();
    let mut layers = vec![base];
    if let Some(toast) = data.toast {
        layers.push(toast_bar(ui, toast));
    }
    if data.drag.active
        && let Some((x, y)) = data.drag.position
    {
        layers.push(ghost(ui, &data, x, y));
    }
    if let Some(confirm) = data.confirm {
        layers.push(confirm_dialog(ui, confirm));
    }
    // Immer ein `stack`, auch mit nur einer Ebene: Wechselte die Wurzel zwischen Spalte und
    // Stapel (Drag-Abbild, Hinweisleiste), verlöre jedes Element des Fensters seinen Zustand –
    // Liste und Ordnerleiste sprangen nach oben, die Liste zeigte kurz nur ihren Abstandshalter.
    stack(layers)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Hinweisleiste unten: „3 Nachrichten nach Archiv verschoben – Rückgängig“.
fn toast_bar<'a>(ui: Ui<'a>, toast: &'a Toast) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let mut line = row![ui.text(toast.text.as_str(), scale.list, p.toast_text)]
        .spacing(ui.gap(3))
        .align_y(Alignment::Center);
    let undo = match (toast.undo, toast.outbox) {
        (Some(step), _) => Some(Message::Action(ActionMsg::Undo(Some(step)))),
        (None, Some(id)) => Some(Message::Outbox(OutboxMsg::Edit(id))),
        (None, None) => None,
    };
    if let Some(undo) = undo {
        line = line.push(
            button(ui.text(tr(UNDO), scale.list_unread, p.toast_text))
                .padding([ui.gap(0), ui.gap(1)])
                .on_press(undo)
                .style(style::flat_button(p, t.radius.small)),
        );
    }
    line = line.push(
        button(ui.icon(Icon::X, t.size.icon_small, p.toast_text))
            .padding(ui.gap(0))
            .on_press(Message::Action(ActionMsg::ToastClose))
            .style(style::flat_button(p, t.radius.small)),
    );
    let bar = container(line)
        .padding([ui.gap(2), ui.gap(3)])
        .style(style::card(
            p.toast_background,
            p.toast_background,
            t.radius.medium,
        ));
    container(bar)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::End)
        .padding(iced::Padding {
            bottom: ui.gap(4) + t.size.status_bar_height,
            ..iced::Padding::new(ui.gap(4))
        })
        .into()
}

/// Statusleiste unten: was gerade läuft – je Konto mit Ordner und Fortschritt.
fn status_bar<'a>(ui: Ui<'a>, data: &MainData<'a>) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let mut line = row![].spacing(ui.gap(5)).align_y(Alignment::Center);
    if data.status_bar.is_empty() {
        line = line.push(
            ui.text(data.status_idle.clone(), scale.meta, p.text_tertiary)
                .wrapping(iced::widget::text::Wrapping::None),
        );
    }
    for entry in &data.status_bar {
        let (icon, color) = if entry.problem {
            (Icon::TriangleAlert, p.warning_text)
        } else {
            (Icon::RefreshCw, p.text_secondary)
        };
        line = line.push(
            row![
                ui.icon(icon, t.size.icon_small, color),
                ui.text(entry.text.clone(), scale.meta, color)
                    .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(ui.gap(1))
            .align_y(Alignment::Center),
        );
    }
    if let Some(release) = data.update {
        let update_text = if data.packaged {
            UPDATE_PACKAGED
        } else {
            UPDATE_AVAILABLE
        };
        line = line.push(Space::new().width(Length::Fill));
        line = line.push(
            row![
                button(
                    row![
                        ui.icon(Icon::Download, t.size.icon_small, p.accent_text),
                        ui.text(
                            trf(update_text, &[("version", &release.version)]),
                            scale.meta,
                            p.accent_text
                        )
                        .wrapping(iced::widget::text::Wrapping::None),
                    ]
                    .spacing(ui.gap(1))
                    .align_y(Alignment::Center),
                )
                .padding([0.0, ui.gap(1)])
                .on_press(Message::OpenUpdate)
                .style(style::flat_button(p, t.radius.small)),
                ui.tip(
                    button(ui.icon(Icon::X, t.size.icon_small, p.text_tertiary))
                        .padding(2)
                        .on_press(Message::DismissUpdate)
                        .style(style::flat_button(p, t.radius.small)),
                    tr("Hinweis ausblenden"),
                ),
            ]
            .spacing(ui.gap(1))
            .align_y(Alignment::Center),
        );
    }
    container(line)
        .padding([0.0, ui.gap(3)])
        .width(Length::Fill)
        .center_y(t.size.status_bar_height)
        .clip(true)
        .style(style::surface(p.sidebar, p.text))
        .into()
}

/// Rückfrage (endgültig löschen, zwischen Konten verschieben); sperrt das Fenster darunter.
fn confirm_dialog<'a>(ui: Ui<'a>, confirm: &'a Confirm) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let buttons = row![
        Space::new().width(Length::Fill),
        button(ui.text(tr(CANCEL), scale.list, p.text))
            .padding([ui.gap(1), ui.gap(3)])
            .on_press(Message::Action(ActionMsg::Confirm(false)))
            .style(style::secondary_button(p, t.radius.medium)),
        button(ui.text(confirm.button.as_str(), scale.list_unread, p.on_accent))
            .padding([ui.gap(1), ui.gap(3)])
            .on_press(Message::Action(ActionMsg::Confirm(true)))
            .style(style::primary_button(p, t.radius.medium)),
    ]
    .spacing(ui.gap(2));
    let card = container(
        column![
            ui.text(confirm.text.as_str(), scale.mail_body, p.text),
            buttons
        ]
        .spacing(ui.gap(4)),
    )
    .padding(ui.gap(4))
    .width(440)
    .style(style::card(p.background, p.border, t.radius.large));
    let mut scrim = p.text;
    scrim.a = 0.25;
    opaque(
        container(card)
            .center(Length::Fill)
            .style(style::fill(scrim)),
    )
}

/// Wo der Zeiger auf dem Drag-Abbild liegt: so weit vom linken Rand, senkrecht mittig – als
/// hielte man die Pille fest.
pub const GHOST_GRIP: f32 = 12.0;

/// Drag-Abbild unter dem Zeiger: Anzahl der gezogenen Mails. Es fängt keine Maus-Ereignisse ab
/// (keine Interaktion, siehe `stack`): Ordner darunter erkennen den Zeiger weiter als Ziel.
fn ghost<'a>(ui: Ui<'a>, data: &MainData<'a>, x: f32, y: f32) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let text = match data.drag.pressed() {
        Some(crate::drag::Dragged::Folder(_)) => tr("Ordner").to_owned(),
        _ => message_count(data.selected_count.max(1)),
    };
    let line = iced::widget::text::LineHeight::default()
        .to_absolute(scale.meta.size.into())
        .0;
    let height = t.size.icon_small.max(line) + 2.0 * ui.gap(1);
    pin(container(
        row![
            ui.icon(Icon::Mail, t.size.icon_small, p.on_accent),
            ui.text(text, scale.meta, p.on_accent),
        ]
        .spacing(ui.gap(1))
        .align_y(Alignment::Center),
    )
    .height(height)
    .center_y(height)
    .padding([0.0, ui.gap(2)])
    .style(style::card(p.accent, p.accent, t.radius.medium)))
    .x(x - GHOST_GRIP)
    .y(y - height / 2.0)
    .into()
}

/// Kontofarbe aus den Tokens (nur als Punkt, nie als Fläche).
pub fn account_color(ui: Ui<'_>, index: usize) -> iced::Color {
    let colors = &ui.t.color.accounts;
    colors
        .get(index % colors.len().max(1))
        .and_then(|c| crate::theme::parse_hex("color.accounts", &c.value).ok())
        .unwrap_or(ui.p.text_tertiary)
}

/// Ordnerleiste. `top`: Sie reicht bis an den oberen Fensterrand (links) und trägt dort Logo
/// und Zugfläche; rechts steht die Aktionsleiste darüber.
fn folder_pane<'a>(ui: Ui<'a>, data: &MainData<'a>, top: bool) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;

    let logo = container(ui.icon(Icon::Mail, t.size.icon_regular, p.on_accent))
        .center(t.size.min_target - 4.0)
        .style(style::card(p.accent, p.accent, t.radius.medium));
    let brand = row![logo, ui.text("Franko", scale.section, p.text).size(17.0)]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center);

    let entry = move |icon: Icon, label: &'a str, source: Source, selected: bool, unread: u32| {
        let color = if selected {
            p.accent_text
        } else {
            p.text_secondary
        };
        let count: Element<'a, Message> = if unread > 0 {
            ui.text(folders::counter(unread), scale.list_unread, color)
                .into()
        } else {
            Space::new().into()
        };
        button(
            container(
                row![
                    ui.icon(icon, t.size.icon_regular, color),
                    clipped(
                        ui.text(
                            label,
                            if selected {
                                scale.list_unread
                            } else {
                                scale.list
                            },
                            if selected { p.accent_text } else { p.text }
                        )
                        .wrapping(iced::widget::text::Wrapping::None)
                    ),
                    count,
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            )
            .center_y(Length::Fill),
        )
        .width(Length::Fill)
        .height(t.size.folder_row)
        .padding([0.0, ui.gap(2)])
        .on_press(Message::SelectSource(source))
        .style(style::folder_item(
            p,
            selected,
            data.drag.highlights(source),
            t.radius.medium,
        ))
    };

    // Im Postausgang ist keine Ansicht gewählt.
    let current = (!data.show_outbox).then_some(data.list.source);
    // Rollen summieren über alle Quellordner der Konten in „Gemeinsam“.
    let role_unseen = |role: Role| -> u32 {
        data.accounts
            .iter()
            .filter(|a| a.in_shared)
            .filter_map(|a| Some((data.roles.get(&a.id)?, data.folders.get(&a.id)?)))
            .flat_map(|(r, list)| {
                r.sources(role)
                    .into_iter()
                    .filter_map(|id| list.iter().find(|f| f.id == id))
                    .map(|f| f.unseen)
                    .collect::<Vec<_>>()
            })
            .sum()
    };
    // „Gemeinsam“ erst ab zwei Konten und nur mit Einträgen; der Postausgang steht sonst allein.
    let mut shared = column![].spacing(2);
    if !data.shared.is_empty() {
        shared = shared.push(
            container(ui.text(tr("GEMEINSAM"), scale.label, p.text_tertiary))
                .padding([ui.gap(1), ui.gap(2)]),
        );
    }
    for role in data.shared.iter().copied() {
        let source = Source::Shared(role);
        let unread = if role == Role::Sent {
            0
        } else {
            role_unseen(role)
        };
        shared = shared.push(with_menu(
            ui,
            data,
            source,
            entry(
                role_icon(role),
                role_title(role),
                source,
                current == Some(source),
                unread,
            )
            .into(),
        ));
    }
    // Postausgang nur, solange etwas darin liegt.
    if !data.outbox.is_empty() {
        let selected = data.show_outbox;
        let failed = data.outbox.iter().any(|m| m.permanent);
        let color = if selected {
            p.accent_text
        } else if failed {
            p.danger
        } else {
            p.text_secondary
        };
        shared = shared.push(
            button(
                container(
                    row![
                        ui.icon(Icon::Send, t.size.icon_regular, color),
                        clipped(
                            ui.text(
                                tr(OUTBOX),
                                if selected {
                                    scale.list_unread
                                } else {
                                    scale.list
                                },
                                if selected { p.accent_text } else { p.text }
                            )
                            .wrapping(iced::widget::text::Wrapping::None)
                        ),
                        ui.text(data.outbox.len().to_string(), scale.list_unread, color),
                    ]
                    .spacing(ui.gap(2))
                    .align_y(Alignment::Center),
                )
                .center_y(Length::Fill),
            )
            .width(Length::Fill)
            .height(t.size.folder_row)
            .padding([0.0, ui.gap(2)])
            .on_press(Message::Outbox(OutboxMsg::Show))
            .style(style::nav_item(p, selected, t.radius.medium)),
        );
    }

    let accounts: Element<'a, Message> = if data.accounts.is_empty() {
        container(ui.text(
            tr("Noch kein Konto eingerichtet."),
            scale.meta,
            p.text_tertiary,
        ))
        .padding([ui.gap(2), ui.gap(2)])
        .into()
    } else {
        let mut col = column![
            container(ui.text(tr("KONTEN"), scale.label, p.text_tertiary))
                .padding([ui.gap(1), ui.gap(2)])
        ]
        .spacing(2);
        let gap = match data.account_gap {
            AccountGap::None => 0.0,
            AccountGap::Medium => ui.gap(3),
            AccountGap::Large => ui.gap(5),
        };
        // Der Abstand folgt auf Ordner: Zugeklappte Konten bleiben dicht beieinander.
        let mut above = 0.0;
        for (index, account) in data.accounts.iter().enumerate() {
            col = col.push(
                container(account_section(ui, index, account, data))
                    .padding(iced::Padding::ZERO.top(above)),
            );
            above = if account.collapsed { 0.0 } else { gap };
        }
        container(col).padding([ui.gap(2), 0.0]).into()
    };
    let note: Element<'a, Message> = match &data.note {
        Some(text) => container(
            row![
                ui.icon(Icon::KeyRound, t.size.icon_small, p.warning_text),
                ui.text(text.clone(), scale.meta, p.warning_text)
                    .width(Length::Fill),
            ]
            .spacing(ui.gap(1)),
        )
        .padding(ui.gap(2))
        .style(style::card(
            p.warning_background,
            p.warning_background,
            t.radius.medium,
        ))
        .into(),
        None => Space::new().height(0).into(),
    };

    let footer = row![
        ui.tip(
            button(ui.icon(Icon::Settings, t.size.icon_regular, p.text_secondary))
                .padding(ui.gap(1) + 2.0)
                .on_press(Message::OpenSettings)
                .style(style::flat_button(p, t.radius.small)),
            tr("Einstellungen"),
        ),
        ui.tip(
            button(ui.icon(Icon::Plus, t.size.icon_regular, p.text_secondary))
                .padding(ui.gap(1) + 2.0)
                .on_press(Message::OpenAccountWizard)
                .style(style::flat_button(p, t.radius.small)),
            tr(ADD_ACCOUNT),
        ),
    ]
    .spacing(ui.gap(1));

    // Mit eigener Fensterleiste ist der ganze Kopf ein Griff wie die Aktionsleiste (Ziehen
    // verschiebt, Doppelklick maximiert, Rechtsklick öffnet das Fenstermenü) – über die volle
    // Breite der Ordnerleiste, nicht nur Logo und Schriftzug.
    let head: Element<'a, Message> = if top {
        {
            // Unter macOS stehen die Ampelknöpfe über dem Logo: Platz lassen.
            let lead = if data.chrome.is_some() && super::window_bar::SYSTEM_BUTTONS {
                super::window_bar::SYSTEM_BUTTONS_WIDTH
            } else {
                ui.gap(1)
            };
            let brand = container(brand).width(Length::Fill).padding(iced::Padding {
                top: ui.gap(3),
                bottom: ui.gap(3),
                left: ui.gap(2) + lead,
                right: ui.gap(2) + ui.gap(1),
            });
            match data.chrome {
                Some(chrome) => {
                    let window = chrome.window;
                    super::window_bar::drag_area(brand, move |cmd| Message::Window(window, cmd))
                }
                None => brand.into(),
            }
        }
    } else {
        Space::new().height(ui.gap(2)).into()
    };
    let content = column![
        head,
        column![
            // Die Leiste sitzt neben den Einträgen (eingebettet, solange etwas zu scrollen ist),
            // und was nicht schmaler werden kann, endet an ihr (B8).
            ui.grip(
                scrollable(
                    container(column![shared, accounts])
                        .width(Length::Fill)
                        .clip(true)
                )
                .spacing(ui.gap(0))
                .height(Length::Fill)
            ),
            note,
            ui.hline(),
            container(footer).padding([ui.gap(2), 0.0]),
        ]
        .padding([0.0, ui.gap(2)]),
    ];

    container(content)
        .id(ids::FOLDER_PANE)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(style::surface(p.sidebar, p.text))
        .into()
}

/// Ein Konto: Kopf mit Farbe und Name, Verbindungshinweis, abonnierte Ordner als Baum.
fn account_section<'a>(
    ui: Ui<'a>,
    index: usize,
    account: &'a Account,
    data: &MainData<'a>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let color = account_color(ui, account.color);
    let dot = container(Space::new())
        .width(8)
        .height(8)
        .style(style::card(color, color, 4.0));
    let collapsed = account.collapsed;
    let unseen = data
        .folders
        .get(&account.id)
        .map(|f| folders::inbox_unseen(f))
        .unwrap_or_default();
    let count: Element<'a, Message> = if collapsed && unseen > 0 {
        ui.text(folders::counter(unseen), scale.list_unread, p.text)
            .into()
    } else {
        Space::new().into()
    };
    // Zugeklappt nimmt der Kontoname Mails für den Posteingang des Kontos an (Drag & Drop).
    let inbox = Source::Role(index, Role::Inbox);
    let head = button(
        container(
            row![
                dot,
                clipped(
                    ui.text(account.display_name.as_str(), scale.list_unread, p.text)
                        .wrapping(iced::widget::text::Wrapping::None)
                ),
                count,
                ui.icon(
                    if collapsed {
                        Icon::ChevronRight
                    } else {
                        Icon::ChevronDown
                    },
                    t.size.icon_small,
                    p.text_tertiary
                ),
            ]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
        )
        .center_y(Length::Fill),
    )
    .width(Length::Fill)
    .height(t.size.folder_row)
    .padding([0.0, ui.gap(2)])
    .on_press(Message::ToggleAccount(account.id.clone()))
    .style(style::folder_item(
        p,
        false,
        collapsed && data.drag.highlights(inbox),
        t.radius.medium,
    ));
    let mut head = mouse_area(head).on_right_press(Message::Roles(RoleMsg::Menu(Some(index))));
    if collapsed {
        head = head
            .on_enter(Message::Action(ActionMsg::Drag(DragMsg::Enter(inbox))))
            .on_exit(Message::Action(ActionMsg::Drag(DragMsg::Exit(inbox))));
    }
    let open = data.account_menu == Some(index);
    let mut menu: Element<'a, Message> = Space::new().into();
    if open {
        let item = |label: &'a str, checked: Option<bool>, message: Message| {
            let mark: Element<'a, Message> = match checked {
                Some(true) => ui
                    .icon(Icon::Check, t.size.icon_small, p.accent_text)
                    .into(),
                _ => Space::new().width(t.size.icon_small).into(),
            };
            button(
                row![mark, ui.text(label, scale.list, p.text)]
                    .spacing(ui.gap(2))
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([ui.gap(1), ui.gap(2)])
            .on_press(message)
            .style(style::flat_button(p, t.radius.small))
        };
        let step =
            |up: bool| Message::System(crate::app::SystemMsg::MoveAccount(account.id.clone(), up));
        let mut order = column![].spacing(2);
        if data.accounts.len() > 1 {
            order = order.push(ui.hline_soft());
            if index > 0 {
                order = order.push(item(tr(MOVE_UP), None, step(true)));
            }
            if index + 1 < data.accounts.len() {
                order = order.push(item(tr(MOVE_DOWN), None, step(false)));
            }
        }
        menu = container(
            column![
                item(
                    tr(REFRESH),
                    None,
                    Message::RefreshAccount(account.id.clone())
                ),
                item(
                    tr(MENU_ALL_SEEN),
                    None,
                    Message::Action(ActionMsg::AccountSeen(account.id.clone()))
                ),
                ui.hline_soft(),
                item(
                    tr(MENU_SPECIAL_FOLDERS),
                    None,
                    Message::Roles(RoleMsg::Open(index))
                ),
                item(
                    tr(MENU_ALL_FOLDERS),
                    Some(account.folders.show_all),
                    Message::Roles(RoleMsg::ShowAll(index))
                ),
                order,
            ]
            .spacing(2),
        )
        .padding(ui.gap(1))
        .width(Length::Fill)
        .style(style::card(p.background, p.border, t.radius.medium))
        .into();
    }
    let mut col = column![
        ContextMenu::new(head, menu, open, Message::Action(ActionMsg::CloseMenus))
            .width(FOLDER_MENU_WIDTH)
    ]
    .spacing(2);

    if let Some(status) = data.status.get(&account.id)
        && let Some((text, problem)) = status.note()
    {
        let color = if problem {
            p.warning_text
        } else {
            p.text_tertiary
        };
        let icon = if problem {
            Icon::TriangleAlert
        } else {
            Icon::RefreshCw
        };
        let line = row![
            ui.icon(icon, t.size.icon_small, color),
            ui.text(text, scale.meta, color).width(Length::Fill),
        ]
        .spacing(ui.gap(1))
        .align_y(Alignment::Center);
        let mut block = column![line].spacing(ui.gap(0));
        if status.wants_password() {
            // Eigene Zeile, damit der Hinweis auch in schmalen Leisten nicht überlappt.
            block = block.push(
                button(ui.text(tr(ENTER_PASSWORD), scale.meta, p.accent_text))
                    .padding([2.0, ui.gap(1)])
                    .on_press(Message::AskPassword(account.id.clone()))
                    .style(style::flat_button(p, t.radius.small)),
            );
        }
        if matches!(status, SyncStatus::SignIn) {
            // OAuth2-Freigabe abgelaufen: im Assistenten („Server ändern“) neu anmelden.
            block = block.push(
                button(ui.text(tr(SIGN_IN_AGAIN), scale.meta, p.accent_text))
                    .padding([2.0, ui.gap(1)])
                    .on_press(Message::System(crate::app::SystemMsg::EditServers(
                        account.id.clone(),
                    )))
                    .style(style::flat_button(p, t.radius.small)),
            );
        }
        col = col.push(container(block).padding([ui.gap(0), ui.gap(2)]));
    }

    let Some(list) = data.folders.get(&account.id) else {
        return col.into();
    };
    if collapsed {
        return col.into();
    }
    let Some(roles) = data.roles.get(&account.id) else {
        return col.into();
    };
    for folders::TreeRow {
        item,
        fold,
        collapsed,
        unseen,
    } in folders::open_tree(list, roles, &account.folders)
    {
        let (icon_role, label, source, selectable, depth, several) = match &item {
            TreeItem::Role { role, sources } => (
                *role,
                role_title(*role).to_owned(),
                Source::Role(index, *role),
                true,
                0,
                sources.len() > 1,
            ),
            TreeItem::Folder { folder, depth } => (
                roles.role_of(folder),
                folder.display_name(),
                Source::Folder(folder.id),
                folder.info.selectable,
                *depth,
                false,
            ),
        };
        let unread = unseen > 0 && (selectable || collapsed);
        let name_color = if selectable { p.text } else { p.text_tertiary };
        let icon_color = if selectable {
            p.text_secondary
        } else {
            p.text_tertiary
        };
        let count: Element<'a, Message> = if unread {
            ui.text(folders::counter(unseen), scale.list_unread, p.accent_text)
                .into()
        } else {
            Space::new().into()
        };
        let layers: Element<'a, Message> = if several {
            ui.tip(
                ui.icon(Icon::Layers, t.size.icon_small, p.text_tertiary),
                tr(SEVERAL_SOURCES),
            )
        } else {
            Space::new().width(0).into()
        };
        // Eigener Knopf in der Zeile: Der Pfeil klappt, der Rest wählt den Ordner.
        let toggle = fold.map(|name| Message::ToggleFolder(account.id.clone(), name.to_owned()));
        let arrow: Element<'a, Message> = match toggle.clone() {
            Some(toggle) => button(
                container(ui.icon(
                    if collapsed {
                        Icon::ChevronRight
                    } else {
                        Icon::ChevronDown
                    },
                    t.size.icon_small,
                    p.text_tertiary,
                ))
                .id(fold_id(&account.id, fold.unwrap_or_default())),
            )
            // Rechts bündig mit dem Pfeil des Kontos.
            .padding(iced::Padding {
                right: 0.0,
                ..iced::Padding::new(ui.gap(0))
            })
            .on_press(toggle)
            .style(style::flat_button(p, t.radius.small))
            .into(),
            None => Space::new().into(),
        };
        // Ohne Zahl kein Abstand dahinter, sonst rückte der Pfeil ein.
        let tail = if unread {
            row![arrow, count]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center)
        } else {
            row![arrow]
        };
        let indent = ui.gap(3) * depth as f32;
        let selected = !data.show_outbox && data.list.source == source;
        let label_color = if selected { p.accent_text } else { name_color };
        let entry = button(
            container(
                row![
                    Space::new().width(indent),
                    ui.icon(
                        role_icon(icon_role),
                        t.size.icon_regular,
                        if selected { p.accent_text } else { icon_color }
                    ),
                    // Zu lange Namen werden gekürzt, der Zähler bleibt sichtbar.
                    clipped(
                        row![
                            ui.text(
                                label,
                                if unread || selected {
                                    scale.list_unread
                                } else {
                                    scale.list
                                },
                                label_color
                            )
                            .wrapping(iced::widget::text::Wrapping::None),
                            layers,
                        ]
                        .spacing(ui.gap(2))
                        .align_y(Alignment::Center)
                    ),
                    tail,
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            )
            .center_y(Length::Fill),
        )
        .width(Length::Fill)
        .height(t.size.folder_row)
        .padding([0.0, ui.gap(2)])
        .style(style::folder_item(
            p,
            selected,
            selectable && data.drag.highlights(source),
            t.radius.medium,
        ));
        col = col.push(if selectable {
            with_menu(
                ui,
                data,
                source,
                entry.on_press(Message::SelectSource(source)).into(),
            )
        } else {
            // Nicht wählbar (nur Ebene am Server): Die ganze Zeile klappt.
            entry.on_press_maybe(toggle).into()
        });
    }
    col.into()
}

/// Id des Pfeils, der einen Ordner auf- und zuklappt (auch für Tests).
pub fn fold_id(account: &AccountId, folder: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("klappen-{account}-{folder}"))
}

/// Reihenfolge der Konten (Kontextmenü und Kontoseite).
pub const MOVE_UP: &str = "Nach oben";
pub const MOVE_DOWN: &str = "Nach unten";

/// Breite der Kontextmenüs in der Ordnerleiste.
const FOLDER_MENU_WIDTH: f32 = 240.0;

/// Eintrag der Ordnerleiste mit Kontextmenü (Rechtsklick; das Menü erscheint direkt darunter),
/// als Ziel für Drag & Drop und mit dem Formular „Neuer Unterordner“/„Umbenennen“.
fn with_menu<'a>(
    ui: Ui<'a>,
    data: &MainData<'a>,
    source: Source,
    entry: Element<'a, Message>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    // Das Ziel beim Ziehen zeichnet der Eintrag selbst (`style::folder_item`).
    let area = mouse_area(entry)
        .on_right_press(Message::Thread(ThreadMsg::Menu(Some(source))))
        .on_enter(Message::Action(ActionMsg::Drag(DragMsg::Enter(source))))
        .on_exit(Message::Action(ActionMsg::Drag(DragMsg::Exit(source))));

    // Ordner hinter dem Eintrag: der Ordner selbst bzw. das Standardziel der Rolle.
    let folder: Option<(&'a Folder, Role)> = match source {
        Source::Folder(id) => data.folders.iter().find_map(|(a, list)| {
            let f = list.iter().find(|f| f.id == id)?;
            Some((f, data.roles.get(a).map_or(Role::Other, |r| r.role_of(f))))
        }),
        Source::Role(index, role) => (|| {
            let account = data.accounts.get(index)?;
            let target = data.roles.get(&account.id)?.target(role)?;
            data.folders
                .get(&account.id)?
                .iter()
                .find(|f| f.id == target)
                .map(|f| (f, role))
        })(),
        Source::Shared(_) => None,
    };

    let open = data.folder_menu == Some(source);
    let mut menu: Element<'a, Message> = Space::new().into();
    if open {
        let check: Element<'a, Message> = if data.threads_on {
            ui.icon(Icon::Check, t.size.icon_small, p.accent_text)
                .into()
        } else {
            Space::new().width(t.size.icon_small).into()
        };
        let item = |icon: Element<'a, Message>, label: &'a str, message: Message| {
            button(
                row![icon, ui.text(label, scale.list, p.text)]
                    .spacing(ui.gap(2))
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([ui.gap(1), ui.gap(2)])
            .on_press(message)
            .style(style::flat_button(p, t.radius.small))
        };
        let mut items = column![item(
            check,
            tr(MENU_THREADS),
            Message::Thread(ThreadMsg::ToggleSource(source))
        )]
        .spacing(2);
        items = items.push(item(
            ui.icon(Icon::RefreshCw, t.size.icon_small, p.text_secondary)
                .into(),
            tr(REFRESH),
            Message::Refresh(source),
        ));
        if let Some((f, role)) = folder {
            let id = f.id;
            let act = |verb| Message::Action(ActionMsg::Folder(id, verb));
            let icon = |i: Icon| -> Element<'a, Message> {
                ui.icon(i, t.size.icon_small, p.text_secondary).into()
            };
            items = items.push(ui.hline_soft());
            items = items.push(item(
                icon(Icon::MailOpen),
                tr(MENU_ALL_SEEN),
                act(FolderVerb::MarkAllSeen),
            ));
            if matches!(role, Role::Junk | Role::Trash) {
                items = items.push(item(
                    icon(Icon::Trash2),
                    tr(MENU_EMPTY),
                    act(FolderVerb::Empty),
                ));
            }
            if matches!(source, Source::Folder(_)) {
                items = items.push(item(
                    icon(Icon::Plus),
                    tr(MENU_NEW_SUBFOLDER),
                    act(FolderVerb::NewSubfolder),
                ));
                items = items.push(item(
                    icon(Icon::FilePenLine),
                    tr(MENU_RENAME),
                    act(FolderVerb::Rename),
                ));
                // Bei Gmail bewirken Abos nichts.
                let gmail = data.folders.iter().any(|(a, list)| {
                    data.features.get(a).is_some_and(|x| x.gmail) && list.iter().any(|x| x.id == id)
                });
                let subscribe = if f.info.subscribed {
                    item(
                        icon(Icon::EyeOff),
                        tr(MENU_UNSUBSCRIBE),
                        act(FolderVerb::Subscribe(false)),
                    )
                } else {
                    item(
                        icon(Icon::Eye),
                        tr(MENU_SUBSCRIBE),
                        act(FolderVerb::Subscribe(true)),
                    )
                };
                if !gmail {
                    items = items.push(subscribe);
                }
                items = items.push(item(
                    icon(Icon::X),
                    tr(MENU_DELETE_FOLDER),
                    act(FolderVerb::Delete),
                ));
            }
        }
        menu = container(items)
            .padding(ui.gap(1))
            .width(Length::Fill)
            .style(style::card(p.background, p.border, t.radius.medium))
            .into();
    }
    let mut col = column![
        ContextMenu::new(area, menu, open, Message::Action(ActionMsg::CloseMenus))
            .width(FOLDER_MENU_WIDTH)
    ]
    .spacing(2);

    if let (Some(form), Some((f, _))) = (data.folder_form, folder)
        && form.folder == f.id
        && matches!(source, Source::Folder(_))
    {
        let input = text_input(tr("Name des Ordners"), &form.name)
            .on_input(|s| Message::Action(ActionMsg::FormName(s)))
            .on_submit(Message::Action(ActionMsg::FormSubmit))
            .padding([ui.gap(1), ui.gap(2)])
            .style(style::input(p, t.radius.small));
        let buttons = row![
            Space::new().width(Length::Fill),
            button(ui.text(tr(CANCEL), scale.meta, p.text))
                .padding([ui.gap(0), ui.gap(2)])
                .on_press(Message::Action(ActionMsg::FormCancel))
                .style(style::secondary_button(p, t.radius.small)),
            button(ui.text(
                tr(if form.rename {
                    FORM_RENAME
                } else {
                    FORM_CREATE
                }),
                scale.meta,
                p.on_accent
            ))
            .padding([ui.gap(0), ui.gap(2)])
            .on_press(Message::Action(ActionMsg::FormSubmit))
            .style(style::primary_button(p, t.radius.small)),
        ]
        .spacing(ui.gap(1));
        col = col.push(
            container(column![input, buttons].spacing(ui.gap(1)))
                .padding(ui.gap(1))
                .width(Length::Fill)
                .style(style::card(p.background, p.border, t.radius.medium)),
        );
    }
    col.into()
}

/// Ein Knopf der Aktionsleiste.
#[derive(Clone)]
struct Tool {
    icon: Icon,
    /// Tooltip (mit Kürzel bzw. Grund fürs Ausgrauen).
    tip: String,
    /// Beschriftung neben dem Icon.
    text: Option<String>,
    message: Option<Message>,
    /// Trennstrich davor.
    separated: bool,
}

impl Tool {
    fn new(icon: Icon, tip: String, message: Option<Message>) -> Self {
        Self {
            icon,
            tip,
            text: None,
            message,
            separated: false,
        }
    }

    fn label(mut self, text: &str) -> Self {
        self.text = Some(text.to_owned());
        self
    }

    fn after_separator(mut self) -> Self {
        self.separated = true;
        self
    }

    /// Geschätzte Breite in der Leiste (Icon, Innenabstand, Text, Abstand).
    fn width(&self, ui: Ui<'_>) -> f32 {
        let base = ui.t.size.icon_regular + 2.0 * (ui.gap(1) + 2.0) + ui.gap(1);
        let text = self
            .text
            .as_ref()
            .map_or(0.0, |t| t.chars().count() as f32 * 7.5 + ui.gap(1) + 2.0);
        let sep = if self.separated { 1.0 + ui.gap(1) } else { 0.0 };
        base + text + sep
    }
}

/// Worauf die Aktionsleiste wirkt.
#[derive(Debug, Clone, Copy)]
enum Target {
    /// Auswahl der Liste (Hauptfenster).
    List,
    /// Die Mail `id` im Mail-Fenster `window`.
    Window(iced::window::Id, i64),
}

impl Target {
    fn run(self, verb: Verb) -> Message {
        Message::Action(match self {
            Target::List => ActionMsg::Run(verb),
            Target::Window(window, id) => {
                ActionMsg::RunOn(verb, vec![id], crate::app::Origin::Window(window))
            }
        })
    }

    fn respond(self, kind: Kind) -> Message {
        match self {
            Target::List => Message::Respond(kind, Pane::Preview),
            Target::Window(window, _) => Message::Respond(kind, Pane::Window(window)),
        }
    }

    /// Verschiebe-Knopf `index` (in `settings.toolbar.buttons`).
    fn button(self, index: usize) -> Message {
        Message::Action(match self {
            Target::List => ActionMsg::Button(index),
            Target::Window(window, id) => {
                ActionMsg::ButtonOn(index, vec![id], crate::app::Origin::Window(window))
            }
        })
    }
}

/// Was die Knöpfe der Leiste brauchen – im Hauptfenster wie im Mail-Fenster.
struct Bar<'b, 'a> {
    keys: &'a Keymap,
    target: Target,
    /// Gibt es etwas, worauf die Knöpfe wirken (Auswahl bzw. Mail im Fenster)?
    any: bool,
    /// Im Spam: „Kein Spam“ statt „Spam“.
    junk: bool,
    /// Sichtbare Verschiebe-Knöpfe: Index, Knopf, nutzbar oder warum nicht.
    buttons: &'b [(usize, &'a MoveButton, Result<(), String>)],
    /// „Gelesen umschalten“.
    seen: Option<Message>,
}

/// Die Knöpfe der Leiste in Konzept-Reihenfolge: Antworten, Allen antworten, Weiterleiten ·
/// Archiv, Spam, Löschen · eigene Verschiebe-Knöpfe · Gelesen, Markieren.
fn tools(bar: &Bar<'_, '_>) -> Vec<Tool> {
    let keys = bar.keys;
    let any = bar.any;
    let target = bar.target;
    let run = |verb: Verb| any.then(|| target.run(verb));
    let respond = |kind: Kind| any.then(|| target.respond(kind));
    let mut out = vec![
        Tool::new(
            Icon::Reply,
            with_key(REPLY, keys, Command::Reply),
            respond(Kind::Reply),
        ),
        Tool::new(
            Icon::ReplyAll,
            with_key(REPLY_ALL, keys, Command::ReplyAll),
            respond(Kind::ReplyAll),
        ),
        Tool::new(
            Icon::Forward,
            with_key(FORWARD, keys, Command::Forward),
            respond(Kind::Forward),
        ),
        Tool::new(
            Icon::Archive,
            with_key(ARCHIVE, keys, Command::Archive),
            run(Verb::Archive),
        )
        .after_separator(),
        if bar.junk {
            Tool::new(
                Icon::ShieldCheck,
                with_key(NOT_SPAM, keys, Command::NotSpam),
                run(Verb::NotSpam),
            )
            .label(tr(NOT_SPAM))
        } else {
            Tool::new(
                Icon::ShieldAlert,
                with_key(SPAM, keys, Command::Spam),
                run(Verb::Spam),
            )
            .label(tr(SPAM))
        },
        Tool::new(
            Icon::Trash2,
            with_key(DELETE, keys, Command::Delete),
            run(Verb::Delete),
        ),
    ];
    for (n, (index, b, state)) in bar.buttons.iter().enumerate() {
        let shortcut = Command::ALL
            .iter()
            .find(|c| c.move_button() == Some(n))
            .and_then(|c| keys.shortcut(*c));
        let tip = match (state, shortcut) {
            (Err(why), _) => format!("{} – {why}", b.label),
            (Ok(()), Some(s)) => format!("{} ({s})", b.label),
            (Ok(()), None) => b.label.clone(),
        };
        let mut tool = Tool::new(
            Icon::from_name(&b.icon).unwrap_or(Icon::Folder),
            tip,
            state.is_ok().then(|| target.button(*index)),
        );
        if b.show_label {
            tool = tool.label(&b.label);
        }
        if n == 0 {
            tool = tool.after_separator();
        }
        out.push(tool);
    }
    out.push(
        Tool::new(
            Icon::MailOpen,
            with_key(TOGGLE_SEEN, keys, Command::ToggleSeen),
            bar.seen.clone(),
        )
        .after_separator(),
    );
    out.push(Tool::new(
        Icon::Star,
        with_key(TOGGLE_FLAG, keys, Command::ToggleFlag),
        run(Verb::ToggleFlag),
    ));
    out
}

/// Knopf der Aktionsleiste (Icon, ggf. Beschriftung, Tooltip; ohne Nachricht ausgegraut).
fn tool_button<'a>(ui: Ui<'a>, tool: Tool) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let color = if tool.message.is_some() {
        p.text_secondary
    } else {
        p.text_tertiary
    };
    let mut content = row![ui.icon(tool.icon, t.size.icon_regular, color)]
        .spacing(ui.gap(1) + 2.0)
        .align_y(Alignment::Center);
    if let Some(text) = tool.text {
        content = content.push(ui.text(text, t.typography.scale.list, color));
    }
    ui.tip(
        button(content)
            .padding(ui.gap(1) + 2.0)
            .on_press_maybe(tool.message)
            .style(style::flat_button(p, t.radius.small)),
        tool.tip,
    )
}

/// Trennstrich zwischen Knopfgruppen.
fn tool_separator<'a>(ui: Ui<'a>) -> Element<'a, Message> {
    container(Space::new())
        .width(1)
        .height(ui.t.size.icon_regular + 6.0)
        .style(style::fill(ui.p.border))
        .into()
}

/// Hängt die Knöpfe an `bar`, solange `room` reicht; der Rest (ab dem ersten, der nicht passt)
/// kommt zurück und gehört ins „…“-Menü.
fn place_tools<'a>(
    ui: Ui<'a>,
    mut bar: iced::widget::Row<'a, Message>,
    tools: Vec<Tool>,
    mut room: f32,
) -> (iced::widget::Row<'a, Message>, Vec<Tool>) {
    let mut overflowed = Vec::new();
    for tool in tools {
        let w = tool.width(ui);
        if overflowed.is_empty() && w <= room {
            room -= w;
            if tool.separated {
                bar = bar.push(tool_separator(ui));
            }
            bar = bar.push(tool_button(ui, tool));
        } else {
            overflowed.push(tool);
        }
    }
    (bar, overflowed)
}

/// Breite des „…“-Knopfs samt Abstand.
fn more_width(ui: Ui<'_>) -> f32 {
    ui.t.size.icon_regular + 2.0 * (ui.gap(1) + 2.0) + ui.gap(1)
}

/// Einträge eines „…“-Menüs aus Knöpfen, die nicht in die Leiste passen.
fn overflow_items(overflowed: Vec<Tool>) -> Vec<(Icon, String, Option<Message>)> {
    overflowed
        .into_iter()
        .map(|tool| {
            let label = tool.text.unwrap_or(tool.tip);
            (tool.icon, label, tool.message)
        })
        .collect()
}

/// Aktionsleiste; was nicht in die Breite passt, steht im „…“-Menü (zweiter Rückgabewert).
fn toolbar<'a>(ui: Ui<'a>, data: &MainData<'a>) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let icon_size = t.size.icon_regular;

    let new_mail = button(
        row![
            ui.icon(Icon::SquarePen, icon_size, p.on_accent),
            ui.text(tr(NEW_MAIL), scale.section, p.on_accent),
        ]
        .spacing(ui.gap(1) + 2.0)
        .align_y(Alignment::Center),
    )
    .padding([ui.gap(1) + 2.0, ui.gap(3)])
    .on_press(Message::NewMail)
    .style(style::primary_button(p, t.radius.medium));

    // Suchfeld (M09) mit Bereich daneben.
    let search_width = 260.0;
    let scope_width = 132.0;
    let field = text_input(tr(SEARCH), &data.search.text)
        .id(ids::SEARCH)
        .on_input(|text| Message::Search(SearchMsg::Input(text)))
        .on_submit(Message::Search(SearchMsg::Submit))
        .size(scale.list.size)
        .font(style::font_for_weight(scale.list.weight))
        .padding(0)
        .width(Length::Fill)
        .style(style::bare_input(p));
    let trailing: Element<'a, Message> = if data.search.text.is_empty() && !data.search.active() {
        ui.text(
            data.keymap
                .shortcut(Command::Search)
                .map(|s| s.to_string())
                .unwrap_or_default(),
            scale.meta,
            p.text_tertiary,
        )
        .into()
    } else {
        ui.tip(
            button(ui.icon(Icon::X, t.size.icon_small, p.text_secondary))
                .padding(2)
                .on_press(Message::Search(SearchMsg::Clear))
                .style(style::flat_button(p, t.radius.small)),
            tr(END_SEARCH),
        )
    };
    let search = row![
        container(
            row![
                ui.icon(Icon::Search, t.size.icon_small, p.text_tertiary),
                field,
                trailing,
            ]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
        )
        .padding([ui.gap(1) + 2.0, ui.gap(2)])
        .width(search_width)
        .style(style::field(p, t.radius.medium)),
        pick_list(&SCOPES[..], Some(data.search.scope), |s| {
            Message::Search(SearchMsg::Scope(s))
        })
        .text_size(scale.meta.size)
        .padding([ui.gap(1) + 2.0, ui.gap(2)])
        .width(scope_width)
        .style(style::select(p, t.radius.medium))
        .menu_style(style::menu(p, t.radius.small)),
    ]
    .spacing(ui.gap(1))
    .align_y(Alignment::Center);

    // Platz für die Knöpfe: Fenster minus Ordnerleiste, Ränder, „Neu“, „…“ und Suche.
    let all = tools(&Bar {
        keys: data.keymap,
        target: Target::List,
        any: data.selected_count > 0,
        junk: data.junk,
        buttons: &data.buttons,
        seen: if data.selected_count > 1 {
            Some(Target::List.run(Verb::ToggleSeen))
        } else {
            data.preview.is_some().then_some(Message::ToggleSeen)
        },
    });
    let room = data.width
        - data.pane_widths.0
        - 1.0
        - 2.0 * ui.gap(3)
        - 96.0
        - ui.gap(1)
        - more_width(ui)
        - search_width
        - ui.gap(1)
        - scope_width
        - ui.gap(3)
        - data
            .chrome
            .map_or(0.0, |_| super::window_bar::controls_width() + ui.gap(2));
    let (mut bar, overflowed) = place_tools(
        ui,
        row![new_mail].spacing(ui.gap(1)).align_y(Alignment::Center),
        all,
        room,
    );
    // Das Menü hängt am Knopf selbst: Er steht je nach Fensterbreite und Zahl der Knöpfe an
    // einer anderen Stelle, eine feste Lage vom rechten Rand aus traf ihn nur bei schmalem Fenster.
    let more = container(
        ui.tip(
            button(ui.icon(Icon::Ellipsis, icon_size, p.text_secondary))
                .padding(ui.gap(1) + 2.0)
                .on_press(Message::Action(ActionMsg::Overflow(!data.overflow)))
                .style(style::toggle_button(p, data.overflow, t.radius.small)),
            tr(MORE),
        ),
    )
    .id(ids::MORE);
    bar = bar.push(
        ContextMenu::new(
            more,
            overflow_menu(ui, data, overflowed),
            data.overflow,
            Message::Action(ActionMsg::CloseMenus),
        )
        .width(OVERFLOW_WIDTH),
    );
    bar = bar.push(Space::new().width(Length::Fill)).push(search);

    let mut padding = iced::Padding::from([0.0, ui.gap(3)]);
    // Ohne Ordnerleiste links stehen die Ampelknöpfe von macOS über der Aktionsleiste.
    if data.chrome.is_some()
        && super::window_bar::SYSTEM_BUTTONS
        && data.layout.folders != FolderPane::Left
    {
        padding.left = super::window_bar::SYSTEM_BUTTONS_WIDTH;
    }
    if let Some(chrome) = data.chrome {
        // Knöpfe bündig in der Ecke; leere Flächen der Leiste ziehen das Fenster.
        let window = chrome.window;
        bar = bar
            .push(Space::new().width(ui.gap(1)))
            .push(super::window_bar::controls(
                &ui,
                chrome.maximized,
                t.size.toolbar_height,
                move |cmd| Message::Window(window, cmd),
            ));
        padding.right = 0.0;
    }
    let bar = container(bar)
        .id(ids::TOOLBAR)
        .padding(padding)
        .center_y(t.size.toolbar_height)
        .width(Length::Fill)
        .style(style::surface(p.background, p.text));
    match data.chrome {
        Some(chrome) => {
            let window = chrome.window;
            super::window_bar::drag_area(bar, move |cmd| Message::Window(window, cmd))
        }
        None => bar.into(),
    }
}

/// Was die Aktionsleiste eines Mail-Fensters braucht.
pub struct WindowBar<'a> {
    pub window: iced::window::Id,
    /// Die angezeigte Mail.
    pub id: i64,
    pub keys: &'a Keymap,
    /// Die Mail liegt im Spam: „Kein Spam“ statt „Spam“.
    pub junk: bool,
    /// Sichtbare Verschiebe-Knöpfe, nutzbar oder nicht für die Mail dieses Fensters.
    pub buttons: Vec<(usize, &'a MoveButton, Result<(), String>)>,
    /// Breite des Fensters.
    pub width: f32,
    /// „…“-Menü offen.
    pub overflow: bool,
}

/// Aktionsleiste eines Mail-Fensters: dieselben Knöpfe wie im Hauptfenster samt eigenen
/// Verschiebe-Knöpfen (B9), sie wirken auf die angezeigte Mail. Was nicht in die Breite passt,
/// steht im „…“-Menü, dort auch „Endgültig löschen“.
pub fn window_bar<'a>(ui: Ui<'a>, bar: WindowBar<'a>) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let target = Target::Window(bar.window, bar.id);
    let all = tools(&Bar {
        keys: bar.keys,
        target,
        any: true,
        junk: bar.junk,
        buttons: &bar.buttons,
        seen: Some(target.run(Verb::ToggleSeen)),
    });
    let room = bar.width - 2.0 * ui.gap(3) - more_width(ui);
    let (row, overflowed) = place_tools(
        ui,
        row![].spacing(ui.gap(1)).align_y(Alignment::Center),
        all,
        room,
    );
    let mut items = overflow_items(overflowed);
    items.push((
        Icon::Trash2,
        with_key(DELETE_FOREVER, bar.keys, Command::DeleteForever),
        Some(target.run(Verb::DeleteForever)),
    ));
    let window = bar.window;
    let more = ui.tip(
        button(ui.icon(Icon::Ellipsis, t.size.icon_regular, p.text_secondary))
            .padding(ui.gap(1) + 2.0)
            .on_press(Message::Action(ActionMsg::WindowOverflow(
                window,
                !bar.overflow,
            )))
            .style(style::toggle_button(p, bar.overflow, t.radius.small)),
        tr(MORE),
    );
    let row = row.push(
        ContextMenu::new(
            more,
            menu_card(ui, items),
            bar.overflow,
            Message::Action(ActionMsg::WindowOverflow(window, false)),
        )
        .width(OVERFLOW_WIDTH),
    );
    container(row)
        .padding([ui.gap(1), ui.gap(3)])
        .width(Length::Fill)
        .into()
}

/// Breite des „…“-Menüs.
const OVERFLOW_WIDTH: f32 = 280.0;

/// „…“-Menü: Knöpfe, die nicht in die Leiste passen, und „Endgültig löschen“.
fn overflow_menu<'a>(
    ui: Ui<'a>,
    data: &MainData<'a>,
    overflowed: Vec<Tool>,
) -> Element<'a, Message> {
    let any = data.selected_count > 0;
    let mut items = overflow_items(overflowed);
    items.push((
        Icon::Trash2,
        with_key(DELETE_FOREVER, data.keymap, Command::DeleteForever),
        any.then_some(Message::Action(ActionMsg::Run(Verb::DeleteForever))),
    ));
    // Layout: Ordnerleiste ein-/ausblenden (F9); ohne Ordnerleiste auch die Einstellungen.
    let hidden = !data.layout.folders.visible();
    items.push((
        Icon::List,
        with_key(
            if hidden { SHOW_FOLDERS } else { HIDE_FOLDERS },
            data.keymap,
            Command::ToggleFolderPane,
        ),
        Some(Message::Layout(crate::app::LayoutMsg::ToggleFolderPane)),
    ));
    if hidden {
        items.push((
            Icon::Settings,
            tr(SETTINGS).to_owned(),
            Some(Message::OpenSettings),
        ));
    }
    // Hilfe, Tastenkürzel und „Über Franko“ stehen in den Einstellungen (unten in der
    // Navigation); F1 öffnet die Hilfe zur Oberfläche.
    menu_card(ui, items)
}

/// Füllt den Rest einer Zeile und schneidet überlangen Text ab, damit er nicht in die Icons
/// dahinter läuft.
pub(super) fn clipped<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content).width(Length::Fill).clip(true).into()
}

/// Menü als Karte aus Einträgen (Icon, Text, Nachricht; ohne Nachricht ausgegraut).
pub(super) fn menu_card<'a>(
    ui: Ui<'a>,
    items: Vec<(Icon, String, Option<Message>)>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let mut col = column![].spacing(2);
    for (icon, label, message) in items {
        let color = if message.is_some() {
            p.text
        } else {
            p.text_tertiary
        };
        col = col.push(
            button(
                row![
                    ui.icon(icon, t.size.icon_small, color),
                    ui.text(label, scale.list, color),
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([ui.gap(1), ui.gap(2)])
            .on_press_maybe(message)
            .style(style::flat_button(p, t.radius.small)),
        );
    }
    container(col)
        .padding(ui.gap(1))
        .width(Length::Fill)
        .style(style::card(p.background, p.border, t.radius.medium))
        .into()
}

fn list<'a>(ui: Ui<'a>, data: &MainData<'a>) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let state = data.list;
    let q = state.query;

    let chip = move |label: &'a str, selected: bool, message: Message| {
        button(ui.text(
            label,
            if selected {
                scale.list_unread
            } else {
                scale.list
            },
            if selected {
                p.accent_text
            } else {
                p.text_secondary
            },
        ))
        .padding([ui.gap(1), ui.gap(1) + 2.0])
        .on_press(message)
        .style(style::chip(p, selected))
    };

    let searching = data.search.active();
    let title = ui
        .text(
            if searching {
                tr(SEARCH_TITLE).to_owned()
            } else {
                data.title.clone()
            },
            scale.section,
            p.text,
        )
        .size(17.0)
        .width(Length::Fill)
        .wrapping(iced::widget::text::Wrapping::None);
    let header: Element<'a, Message> = if searching {
        // Suche: Chips unter der Überschrift (Ungelesen, Markiert, Mit Anhang, Zeitraum, Konto).
        let mut chips = row![
            chip(
                tr(FILTER_UNREAD),
                q.unread,
                Message::ToggleFilter(Filter::Unread)
            ),
            chip(
                tr(FILTER_FLAGGED),
                q.flagged,
                Message::ToggleFilter(Filter::Flagged)
            ),
            chip(
                tr(FILTER_WITH_ATTACHMENTS),
                q.attachments,
                Message::ToggleFilter(Filter::Attachments)
            ),
            pick_list(&PERIODS[..], Some(data.search.period), |period| {
                Message::Search(SearchMsg::Period(period))
            })
            .text_size(scale.meta.size)
            .padding([ui.gap(1), ui.gap(1) + 2.0])
            .style(style::select(p, t.radius.small))
            .menu_style(style::menu(p, t.radius.small)),
        ]
        .spacing(2)
        .align_y(Alignment::Center);
        if data.accounts.len() > 1 {
            let choices: Vec<AccountChoice> = std::iter::once(AccountChoice {
                index: None,
                name: tr(ALL_ACCOUNTS).to_owned(),
            })
            .chain(
                data.accounts
                    .iter()
                    .enumerate()
                    .map(|(i, a)| AccountChoice {
                        index: Some(i),
                        name: a.display_name.clone(),
                    }),
            )
            .collect();
            let current = choices
                .iter()
                .find(|c| c.index == data.search.account)
                .cloned();
            chips = chips.push(
                pick_list(choices, current, |c: AccountChoice| {
                    Message::Search(SearchMsg::Account(c.index))
                })
                .text_size(scale.meta.size)
                .padding([ui.gap(1), ui.gap(1) + 2.0])
                .style(style::select(p, t.radius.small))
                .menu_style(style::menu(p, t.radius.small)),
            );
        }
        column![title, chips.wrap().vertical_spacing(2)]
            .spacing(ui.gap(1))
            .into()
    } else {
        row![
            // Ein langer Ordnername endet vor den Filtern.
            clipped(title),
            chip(tr(FILTER_ALL), !state.has_filter(), Message::ClearFilters),
            chip(
                tr(FILTER_UNREAD),
                q.unread,
                Message::ToggleFilter(Filter::Unread)
            ),
            chip(
                tr(FILTER_FLAGGED),
                q.flagged,
                Message::ToggleFilter(Filter::Flagged)
            ),
            chip(
                tr(FILTER_ATTACHMENTS),
                q.attachments,
                Message::ToggleFilter(Filter::Attachments)
            ),
        ]
        .spacing(2)
        .align_y(Alignment::Center)
        .into()
    };

    let count = state.ids.len();
    let messages = state.count;
    let sort = row![
        ui.text(
            if searching {
                let mut line = if messages == 1 {
                    tr("1 Treffer").to_owned()
                } else {
                    trf("{n} Treffer", &[("n", &number(messages as u64))])
                };
                if !state.server.is_empty() {
                    line.push_str(" · ");
                    line.push_str(&trf(
                        "{n} vom Server",
                        &[("n", &number(state.server.len() as u64))],
                    ));
                }
                if data.search.server_running {
                    line.push_str(" · ");
                    line.push_str(tr(SERVER_RUNNING));
                }
                line
            } else if state.loaded {
                message_count(messages)
            } else {
                String::new()
            },
            scale.meta,
            p.text_tertiary
        ),
        ui.tip(
            button(
                container(ui.icon(Icon::RefreshCw, t.size.icon_small, p.text_secondary))
                    .id(REFRESH_BUTTON)
            )
            .padding(ui.gap(1))
            .on_press(Message::Refresh(state.source))
            .style(style::toggle_button(p, false, t.radius.small)),
            with_key(REFRESH, data.keymap, Command::Refresh),
        ),
        Space::new().width(Length::Fill),
        pick_list(&SORTS[..], Some(SortChoice(q.sort)), |c: SortChoice| {
            Message::SetSort(c.0)
        })
        .text_size(scale.meta.size)
        .padding([2.0, ui.gap(2)])
        .style(style::select(p, t.radius.small))
        .menu_style(style::menu(p, t.radius.small)),
        ui.tip(
            button(ui.icon(
                Icon::ArrowUpDown,
                t.size.icon_small,
                if q.reverse {
                    p.accent_text
                } else {
                    p.text_secondary
                }
            ))
            .padding(ui.gap(1))
            .on_press(Message::ToggleReverse)
            .style(style::toggle_button(p, q.reverse, t.radius.small)),
            tr("Reihenfolge umkehren"),
        ),
    ]
    .spacing(ui.gap(1))
    .align_y(Alignment::Center);

    let rows: Element<'a, Message> = if count == 0 {
        let hint: Element<'a, Message> = if data.accounts.is_empty() {
            ui.text(
                tr("Sobald ein Konto eingerichtet ist, erscheinen hier die Mails."),
                scale.meta,
                p.text_tertiary,
            )
            .into()
        } else {
            Space::new().into()
        };
        let label = tr(if searching && state.loaded {
            NO_HITS
        } else if state.loaded || data.accounts.is_empty() {
            EMPTY_LIST_TEXT
        } else {
            "Wird geladen …"
        });
        let empty = column![ui.text(label, scale.section, p.text_secondary), hint,]
            .spacing(ui.gap(1))
            .align_x(Alignment::Center);
        ui.grip(
            scrollable(container(empty).center_x(Length::Fill).padding(ui.gap(5)))
                .height(Length::Fill),
        )
    } else {
        let row_height = data.layout.row_height;
        let range = state.range(row_height);
        let shared = matches!(state.source, Source::Shared(_));
        let rows = state.ids[range.clone()].iter().map(move |id| {
            let selected = state.is_selected(*id);
            if is_thread(*id) {
                match state.threads.entries.get(id) {
                    Some(entry) => thread_row(
                        ui,
                        data,
                        entry,
                        state.expanded.contains(id),
                        selected,
                        shared,
                    ),
                    None => Space::new().height(row_height).into(),
                }
            } else if let Some(key) = state.parent_of(*id) {
                let own = state
                    .threads
                    .entries
                    .get(&key)
                    .is_some_and(|e| e.own.contains(id));
                member_row(ui, data, *id, state.rows.get(id), selected, own)
            } else {
                list_row(ui, data, *id, state.rows.get(id), selected, shared)
            }
        });
        ui.grip(if state.has_offsets() {
            virtual_list::view_at(
                ids::LIST_SCROLL,
                &state.offsets,
                range,
                rows.collect::<Vec<_>>(),
                Message::ListScrolled,
            )
        } else {
            virtual_list::view(
                ids::LIST_SCROLL,
                count,
                row_height,
                range,
                rows.collect::<Vec<_>>(),
                Message::ListScrolled,
            )
        })
    };

    // Kontextmenü einer Zeile: in einer Ebene darüber; ein Klick daneben schließt es nur.
    let menu = data.row_menu.and_then(|key| row_menu(ui, data, key));
    let open = menu.is_some();
    let (menu, at) = menu.unwrap_or_else(|| (Space::new().into(), Point::ORIGIN));
    let rows: Element<'a, Message> =
        ContextMenu::new(rows, menu, open, Message::Action(ActionMsg::CloseMenus))
            .width(ROW_MENU_WIDTH)
            .at(at)
            .into();
    let mut body = column![
        container(header).padding([ui.gap(3), ui.gap(3)]),
        container(sort).padding([0.0, ui.gap(3)]),
        container(Space::new()).height(ui.gap(1)),
        ui.hline(),
    ];
    if data.layout.one_line {
        body = body.push(column_header(ui, data)).push(ui.hline());
    }
    let body = body.push(container(rows).height(Length::Fill));

    container(body)
        .id(ids::LIST)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(style::surface(p.background, p.text))
        .into()
}

/// Eine zweizeilige Zeile: Kontostreifen, Ungelesen-Punkt, Absender, Datum, Betreff, Icons.
fn list_row<'a>(
    ui: Ui<'a>,
    data: &MainData<'a>,
    id: i64,
    row: Option<&'a MessageSummary>,
    selected: bool,
    shared: bool,
) -> Element<'a, Message> {
    let ui = if selected { ui.on_selection() } else { ui };
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let height = data.layout.row_height;
    let Some(m) = row else {
        // Zeile noch nicht geladen: leerer Platzhalter gleicher Höhe.
        return container(Space::new())
            .height(height)
            .width(Length::Fill)
            .into();
    };
    let unread = !m.seen;
    let stripe_color = match (shared, data.folder_account.get(&m.folder)) {
        (true, Some(i)) => Some(super::main_window::account_color(
            ui,
            data.accounts.get(*i).map_or(0, |a| a.color),
        )),
        _ => None,
    };
    let stripe: Element<'a, Message> = match stripe_color {
        Some(c) => container(Space::new())
            .width(t.size.account_stripe)
            .height(Length::Fill)
            .style(style::fill(c))
            .into(),
        None => Space::new().width(t.size.account_stripe).into(),
    };
    let dot: Element<'a, Message> = if unread {
        container(Space::new())
            .width(8)
            .height(8)
            .style(style::card(p.accent, p.accent, 4.0))
            .into()
    } else {
        Space::new().width(8).into()
    };
    let from = if m.from_text.is_empty() {
        tr("(unbekannt)")
    } else {
        m.from_text.as_str()
    };
    let subject = if m.subject_text.trim().is_empty() {
        tr("(kein Betreff)")
    } else {
        m.subject_text.as_str()
    };
    let date = m
        .internal_date
        .map(|d| dates::list_date(d, &data.now))
        .unwrap_or_default();
    let mut icons = row![].spacing(ui.gap(1)).align_y(Alignment::Center);
    // Rolle mit mehreren Quellen: dezentes Etikett des Ordners, aus dem die Mail stammt.
    if data.labels
        && let Some(name) = data.folder_names.get(&m.folder)
    {
        icons = icons.push(
            container(ui.text(name.as_str(), scale.meta, p.text_tertiary))
                .padding([0.0, ui.gap(1)])
                .style(style::card(p.background, p.border_soft, t.radius.small)),
        );
    }
    if m.flagged {
        icons = icons.push(ui.icon(Icon::Star, t.size.icon_small, p.warning));
    }
    if m.has_attachments {
        icons = icons.push(ui.icon(Icon::Paperclip, t.size.icon_small, p.text_tertiary));
    }
    // Treffer, den nur die Server-Suche gefunden hat (M09).
    if data.list.server.contains(&id) {
        icons = icons.push(ui.tip(
            ui.icon(Icon::Server, t.size.icon_small, p.accent_text),
            tr(SERVER_HIT),
        ));
    }
    let needles = &data.search.needles;
    let weight = if unread {
        scale.list_unread
    } else {
        scale.list
    };
    if data.layout.one_line {
        let date_color = if unread {
            p.accent_text
        } else {
            p.text_tertiary
        };
        let cells = data.layout.columns.iter().map(|column| {
            let content: Element<'a, Message> = match column {
                Column::From => ui
                    .marked(from, needles, weight, p.text)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
                Column::Subject => row![
                    clipped(
                        ui.marked(
                            subject,
                            needles,
                            scale.list,
                            if unread { p.text } else { p.text_secondary }
                        )
                        .wrapping(iced::widget::text::Wrapping::None)
                    ),
                    icons_one_line(ui, data, m, id),
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center)
                .into(),
                Column::Folder => ui
                    .text(
                        data.folder_names
                            .get(&m.shown_folder())
                            .cloned()
                            .unwrap_or_default(),
                        scale.meta,
                        p.text_tertiary,
                    )
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
                Column::Date => ui
                    .text(date.clone(), scale.meta, date_color)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
                Column::Size => ui
                    .text(
                        crate::reader::human_size(m.size as usize),
                        scale.meta,
                        p.text_tertiary,
                    )
                    .wrapping(iced::widget::text::Wrapping::None)
                    .into(),
            };
            cell(ui, *column, content)
        });
        let content = one_line_row(ui, stripe, dot, Space::new().into(), cells);
        return row_frame(ui, content, height, selected, id);
    }
    let lines = column![
        row![
            clipped(
                ui.marked(from, needles, weight, p.text)
                    .wrapping(iced::widget::text::Wrapping::None)
            ),
            ui.text(
                date,
                scale.meta,
                if unread {
                    p.accent_text
                } else {
                    p.text_tertiary
                }
            ),
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center),
        row![
            clipped(
                ui.marked(
                    subject,
                    needles,
                    scale.list,
                    if unread { p.text } else { p.text_secondary }
                )
                .wrapping(iced::widget::text::Wrapping::None)
            ),
            icons,
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center),
    ]
    .spacing(ui.gap(0));
    let content = row![
        stripe,
        container(dot)
            .center_y(Length::Fill)
            .padding([0.0, ui.gap(2)]),
        container(lines)
            .center_y(Length::Fill)
            .padding([0.0, ui.gap(3)])
            .clip(true),
    ];
    // Derselbe Rahmen wie bei Konversationen: Drücken beginnt Auswahl bzw. Drag & Drop (mit
    // Strg/Shift), Doppelklick öffnet, Rechtsklick zeigt das Kontextmenü.
    row_frame(ui, content.into(), height, selected, id)
}

/// Zeile einer Konversation: Pfeil, Beteiligte, Anzahl, letzte Aktivität, Betreff.
fn thread_row<'a>(
    ui: Ui<'a>,
    data: &MainData<'a>,
    entry: &'a ThreadEntry,
    expanded: bool,
    selected: bool,
    shared: bool,
) -> Element<'a, Message> {
    let ui = if selected { ui.on_selection() } else { ui };
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let height = data.layout.row_height;
    let unread = entry.unread > 0;
    let stripe: Element<'a, Message> = match (shared, data.folder_account.get(&entry.folder)) {
        (true, Some(i)) => container(Space::new())
            .width(t.size.account_stripe)
            .height(Length::Fill)
            .style(style::fill(account_color(
                ui,
                data.accounts.get(*i).map_or(0, |a| a.color),
            )))
            .into(),
        _ => Space::new().width(t.size.account_stripe).into(),
    };
    let dot: Element<'a, Message> = if unread {
        container(Space::new())
            .width(8)
            .height(8)
            .style(style::card(p.accent, p.accent, 4.0))
            .into()
    } else {
        Space::new().width(8).into()
    };
    // Pfeil links vor den Namen; der Betreff steht bündig mit den Betreffs einzelner Mails.
    let chevron = button(ui.icon(
        if expanded {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        },
        t.size.icon_small,
        p.text_secondary,
    ))
    .padding(0)
    .on_press(Message::Thread(ThreadMsg::Toggle(entry.key)))
    .style(style::flat_button(p, t.radius.small));
    let weight = if unread {
        scale.list_unread
    } else {
        scale.list
    };
    let names = entry
        .participants
        .iter()
        .take(3)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    let badge = container(ui.text(
        entry.members.len().to_string(),
        scale.meta,
        p.text_secondary,
    ))
    .padding([0.0, ui.gap(1)])
    .style(style::card(p.background, p.border, 999.0));
    // Ungelesen-Zahl nur, wenn nicht ohnehin alle Mails ungelesen sind.
    let fresh: Element<'a, Message> = if unread && entry.unread < entry.targets().count() {
        ui.text(unread_label(entry.unread), scale.meta, p.accent_text)
            .wrapping(iced::widget::text::Wrapping::None)
            .into()
    } else {
        Space::new().width(0).into()
    };
    let date = entry
        .latest
        .map(|d| dates::list_date(d, &data.now))
        .unwrap_or_default();
    let mut icons = row![].spacing(ui.gap(1));
    if entry.flagged {
        icons = icons.push(ui.icon(Icon::Star, t.size.icon_small, p.warning));
    }
    if entry.attachments {
        icons = icons.push(ui.icon(Icon::Paperclip, t.size.icon_small, p.text_tertiary));
    }
    let subject = if entry.subject.trim().is_empty() {
        tr("(kein Betreff)")
    } else {
        entry.subject.as_str()
    };
    if data.layout.one_line {
        let date_color = if unread {
            p.accent_text
        } else {
            p.text_tertiary
        };
        let mut names = Some(names);
        let mut badge = Some(badge);
        let mut fresh = Some(fresh);
        let mut icons = Some(icons);
        let cells: Vec<Element<'a, Message>> = data
            .layout
            .columns
            .iter()
            .map(|column| {
                let content: Element<'a, Message> = match column {
                    Column::From => row![
                        clipped(
                            ui.text(names.take().unwrap_or_default(), weight, p.text)
                                .wrapping(iced::widget::text::Wrapping::None)
                        ),
                        badge
                            .take()
                            .map_or_else(|| Space::new().into(), Element::from),
                    ]
                    .spacing(ui.gap(1))
                    .align_y(Alignment::Center)
                    .into(),
                    Column::Subject => row![
                        clipped(
                            ui.text(
                                subject,
                                scale.list,
                                if unread { p.text } else { p.text_secondary }
                            )
                            .wrapping(iced::widget::text::Wrapping::None)
                        ),
                        fresh.take().unwrap_or_else(|| Space::new().into()),
                        icons
                            .take()
                            .map_or_else(|| Space::new().into(), Element::from),
                    ]
                    .spacing(ui.gap(2))
                    .align_y(Alignment::Center)
                    .into(),
                    Column::Folder => ui
                        .text(
                            data.folder_names
                                .get(&entry.folder)
                                .cloned()
                                .unwrap_or_default(),
                            scale.meta,
                            p.text_tertiary,
                        )
                        .wrapping(iced::widget::text::Wrapping::None)
                        .into(),
                    Column::Date => ui
                        .text(date.clone(), scale.meta, date_color)
                        .wrapping(iced::widget::text::Wrapping::None)
                        .into(),
                    Column::Size => Space::new().into(),
                };
                cell(ui, *column, content)
            })
            .collect();
        let content = one_line_row(ui, stripe, dot, chevron.into(), cells.into_iter());
        return row_frame(ui, content, height, selected, entry.key);
    }
    let lines = column![
        row![
            chevron,
            // Viele Beteiligte: abschneiden, das Datum bleibt sichtbar.
            clipped(
                row![
                    ui.text(names, weight, p.text)
                        .wrapping(iced::widget::text::Wrapping::None),
                    badge,
                    fresh,
                ]
                .spacing(ui.gap(1))
                .align_y(Alignment::Center)
            ),
            ui.text(
                date,
                scale.meta,
                if unread {
                    p.accent_text
                } else {
                    p.text_tertiary
                }
            ),
        ]
        .spacing(ui.gap(1))
        .align_y(Alignment::Center),
        row![
            clipped(
                ui.text(
                    subject,
                    scale.list,
                    if unread { p.text } else { p.text_secondary }
                )
                .wrapping(iced::widget::text::Wrapping::None)
            ),
            icons,
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center),
    ]
    .spacing(ui.gap(0));
    let content = row![
        stripe,
        container(dot)
            .center_y(Length::Fill)
            .padding([0.0, ui.gap(2)]),
        container(lines)
            .center_y(Length::Fill)
            .padding([0.0, ui.gap(3)])
            .clip(true),
    ];
    row_frame(ui, content.into(), height, selected, entry.key)
}

/// Einzeilige Zeile einer Mail in einer aufgeklappten Konversation.
fn member_row<'a>(
    ui: Ui<'a>,
    data: &MainData<'a>,
    id: i64,
    row: Option<&'a MessageSummary>,
    selected: bool,
    own: bool,
) -> Element<'a, Message> {
    let ui = if selected { ui.on_selection() } else { ui };
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let height = t.size.list_row_one_line;
    let Some(m) = row else {
        return container(Space::new())
            .height(height)
            .width(Length::Fill)
            .into();
    };
    let unread = !m.seen && !own;
    let dot: Element<'a, Message> = if unread {
        container(Space::new())
            .width(6)
            .height(6)
            .style(style::card(p.accent, p.accent, 3.0))
            .into()
    } else {
        Space::new().width(6).into()
    };
    let name = if own {
        tr(ME_TITLE)
    } else if m.from_text.is_empty() {
        tr("(unbekannt)")
    } else {
        m.from_text.as_str()
    };
    let mut who = row![
        ui.text(
            name,
            if unread {
                scale.list_unread
            } else {
                scale.list
            },
            p.text
        )
        .wrapping(iced::widget::text::Wrapping::None)
    ]
    .spacing(ui.gap(1))
    .align_y(Alignment::Center);
    if own {
        who = who.push(sent_tag(ui));
    }
    let date = m
        .internal_date
        .map(|d| dates::full_date(d, &data.now))
        .unwrap_or_default();
    // Eingerückt bis unter die Namen der Konversationszeile (Streifen, Punktspalte, Pfeil).
    let indent =
        t.size.account_stripe + 8.0 + ui.gap(2) * 2.0 + ui.gap(3) + t.size.icon_small - 6.0;
    let content = row![
        Space::new().width(indent),
        container(dot).center_y(Length::Fill),
        container(
            row![clipped(who), ui.text(date, scale.meta, p.text_tertiary)]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center)
        )
        .center_y(Length::Fill)
        .padding(iced::Padding {
            top: 0.0,
            right: ui.gap(3),
            bottom: 0.0,
            left: ui.gap(1) + 2.0,
        })
        .clip(true),
    ];
    row_frame(ui, content.into(), height, selected, id)
}

/// Breite einer Spalte der einzeiligen Liste; der Betreff füllt den Rest.
pub fn column_width(column: Column) -> Length {
    match column {
        Column::From => Length::Fixed(200.0),
        Column::Subject => Length::Fill,
        Column::Folder => Length::Fixed(140.0),
        Column::Date => Length::Fixed(110.0),
        Column::Size => Length::Fixed(72.0),
    }
}

/// Inhalt einer Spalte: feste Breite, abgeschnitten, Datum und Größe rechtsbündig.
fn cell<'a>(ui: Ui<'a>, column: Column, content: Element<'a, Message>) -> Element<'a, Message> {
    let right = matches!(column, Column::Date | Column::Size);
    container(content)
        .width(column_width(column))
        .align_x(if right {
            Alignment::End
        } else {
            Alignment::Start
        })
        .padding(iced::Padding {
            top: 0.0,
            right: ui.gap(2),
            bottom: 0.0,
            left: 0.0,
        })
        .clip(true)
        .into()
}

/// Platz vor den Spalten: Kontostreifen, Ungelesen-Punkt, Pfeil einer Konversation.
fn one_line_lead(ui: Ui<'_>) -> f32 {
    ui.t.size.account_stripe + 8.0 + ui.gap(2) * 2.0 + ui.t.size.icon_small + ui.gap(1)
}

/// Einzeilige Zeile aus Streifen, Punkt, Pfeil (oder Platz) und den Spalten.
fn one_line_row<'a>(
    ui: Ui<'a>,
    stripe: Element<'a, Message>,
    dot: Element<'a, Message>,
    chevron: Element<'a, Message>,
    cells: impl Iterator<Item = Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut columns = row![].align_y(Alignment::Center);
    for c in cells {
        columns = columns.push(c);
    }
    row![
        stripe,
        container(dot)
            .center_y(Length::Fill)
            .padding([0.0, ui.gap(2)]),
        container(chevron)
            .center_y(Length::Fill)
            .width(ui.t.size.icon_small + ui.gap(1)),
        container(columns)
            .center_y(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: ui.gap(1),
                bottom: 0.0,
                left: 0.0,
            })
            .clip(true),
    ]
    .into()
}

/// Icons einer einzeiligen Zeile hinter dem Betreff: Markierung, Anhang, Server-Treffer.
fn icons_one_line<'a>(
    ui: Ui<'a>,
    data: &MainData<'a>,
    m: &MessageSummary,
    id: i64,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let mut icons = row![].spacing(ui.gap(1)).align_y(Alignment::Center);
    if m.flagged {
        icons = icons.push(ui.icon(Icon::Star, t.size.icon_small, p.warning));
    }
    if m.has_attachments {
        icons = icons.push(ui.icon(Icon::Paperclip, t.size.icon_small, p.text_tertiary));
    }
    if data.list.server.contains(&id) {
        icons = icons.push(ui.tip(
            ui.icon(Icon::Server, t.size.icon_small, p.accent_text),
            tr(SERVER_HIT),
        ));
    }
    icons.into()
}

/// Breite des Kontextmenüs der Spaltenköpfe.
const COLUMN_MENU_WIDTH: f32 = 200.0;

/// Spaltenköpfe der einzeiligen Liste: Klick sortiert (zweiter Klick kehrt um), Ziehen auf einen
/// anderen Kopf verschiebt die Spalte, Rechtsklick blendet Spalten ein und aus.
fn column_header<'a>(ui: Ui<'a>, data: &MainData<'a>) -> Element<'a, Message> {
    use crate::app::LayoutMsg;
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let layout = &data.layout;
    let q = data.list.query;
    let mut heads = row![].align_y(Alignment::Center);
    for column in layout.columns.iter().copied() {
        let sorted = crate::app::layout::sort_key(column) == Some(q.sort);
        let dragged = layout.column_drag == Some(column);
        let color = if sorted || dragged {
            p.accent_text
        } else {
            p.text_secondary
        };
        let mut label = row![
            ui.text(tr(column.label()), scale.meta, color)
                .wrapping(iced::widget::text::Wrapping::None)
        ]
        .spacing(ui.gap(1))
        .align_y(Alignment::Center);
        if sorted {
            label = label.push(ui.icon(
                if q.reverse {
                    Icon::ChevronUp
                } else {
                    Icon::ChevronDown
                },
                t.size.icon_small - 2.0,
                color,
            ));
        }
        heads = heads.push(
            mouse_area(cell(ui, column, label.into()))
                .on_press(Message::Layout(LayoutMsg::ColumnPressed(column)))
                .on_release(Message::Layout(LayoutMsg::ColumnReleased(column)))
                .on_right_press(Message::Layout(LayoutMsg::ColumnMenu(true)))
                .interaction(mouse::Interaction::Pointer),
        );
    }
    // Rechts derselbe Rand wie in den Zeilen (`one_line_row`), damit die Spalten fluchten.
    let bar =
        container(row![Space::new().width(one_line_lead(ui)), heads].align_y(Alignment::Center))
            .padding(iced::Padding {
                top: 0.0,
                right: ui.gap(1),
                bottom: 0.0,
                left: 0.0,
            })
            .center_y(t.size.list_row_one_line_compact)
            .width(Length::Fill)
            .style(style::surface(p.sidebar, p.text));
    let items = Column::ALL
        .iter()
        .filter(|c| c.can_hide())
        .map(|c| {
            let shown = layout.columns.contains(c);
            (
                if shown { Icon::Check } else { Icon::Square },
                tr(c.label()).to_owned(),
                Some(Message::Layout(LayoutMsg::ToggleColumn(*c))),
            )
        })
        .collect();
    ContextMenu::new(
        bar,
        menu_card(ui, items),
        layout.column_menu,
        Message::Action(ActionMsg::CloseMenus),
    )
    .width(COLUMN_MENU_WIDTH)
    .at(Point::new(
        one_line_lead(ui),
        t.size.list_row_one_line_compact,
    ))
    .into()
}

/// Markierung „Gesendet“ für eigene Antworten.
pub fn sent_tag<'a>(ui: Ui<'a>) -> Element<'a, Message> {
    let p = ui.p;
    container(ui.text(tr(SENT_TAG), ui.t.typography.scale.meta, p.text_secondary))
        .padding([0.0, ui.gap(1) + 2.0])
        .style(style::card(p.background, p.border, 999.0))
        .into()
}

/// Rahmen einer Listenzeile: Trennlinie, Auswahl, Klick und Doppelklick.
fn row_frame<'a>(
    ui: Ui<'a>,
    content: Element<'a, Message>,
    height: f32,
    selected: bool,
    key: i64,
) -> Element<'a, Message> {
    let p = ui.p;
    let cell = column![
        container(content)
            .height(height - 1.0)
            .width(Length::Fill)
            .clip(true),
        container(Space::new())
            .height(1)
            .width(Length::Fill)
            .style(style::fill(p.border_soft)),
    ];
    mouse_area(
        container(cell)
            .height(height)
            .width(Length::Fill)
            .style(style::list_row(p, selected)),
    )
    .on_press(Message::Action(ActionMsg::Drag(DragMsg::PressRow(key))))
    .on_double_click(Message::OpenWindow(key))
    .on_right_press(Message::Action(ActionMsg::RowMenu(Some(key))))
    .interaction(mouse::Interaction::Pointer)
    .into()
}

/// Breite des Kontextmenüs einer Zeile.
const ROW_MENU_WIDTH: f32 = 260.0;

/// Kontextmenü einer Zeile und seine Lage (unter ihr im sichtbaren Bereich der Liste).
fn row_menu<'a>(
    ui: Ui<'a>,
    data: &MainData<'a>,
    key: i64,
) -> Option<(Element<'a, Message>, Point)> {
    let state = data.list;
    let index = state.index_of(key)?;
    let row_height = data.layout.row_height;
    let top = if state.has_offsets() {
        state.offsets.get(index + 1).copied()?
    } else {
        (index + 1) as f32 * row_height
    } - state.offset;
    let keys = data.keymap;
    let run = |verb: Verb| Some(Message::Action(ActionMsg::Run(verb)));
    let mut items: Vec<(Icon, String, Option<Message>)> = vec![
        (
            Icon::Archive,
            with_key(ARCHIVE, keys, Command::Archive),
            run(Verb::Archive),
        ),
        if data.junk {
            (
                Icon::ShieldCheck,
                with_key(NOT_SPAM, keys, Command::NotSpam),
                run(Verb::NotSpam),
            )
        } else {
            (
                Icon::ShieldAlert,
                with_key(SPAM, keys, Command::Spam),
                run(Verb::Spam),
            )
        },
        (
            Icon::Trash2,
            with_key(DELETE, keys, Command::Delete),
            run(Verb::Delete),
        ),
        (
            Icon::MailOpen,
            with_key(TOGGLE_SEEN, keys, Command::ToggleSeen),
            run(Verb::ToggleSeen),
        ),
        (
            Icon::Star,
            with_key(TOGGLE_FLAG, keys, Command::ToggleFlag),
            run(Verb::ToggleFlag),
        ),
    ];
    for (index, b, state) in &data.buttons {
        items.push((
            Icon::from_name(&b.icon).unwrap_or(Icon::Folder),
            b.label.clone(),
            state
                .is_ok()
                .then_some(Message::Action(ActionMsg::Button(*index))),
        ));
    }
    items.push((
        Icon::Trash2,
        with_key(DELETE_FOREVER, keys, Command::DeleteForever),
        run(Verb::DeleteForever),
    ));
    let height = items.len() as f32 * (ui.t.size.min_target + 2.0) + 2.0 * ui.gap(1);
    let y = top.min(state.height - height).max(0.0);
    Some((menu_card(ui, items), Point::new(ui.gap(5), y)))
}

fn preview<'a>(ui: Ui<'a>, data: &MainData<'a>) -> Element<'a, Message> {
    let p = ui.p;
    let scale = &ui.t.typography.scale;
    if data.list.multiple() {
        return container(
            column![
                ui.icon(Icon::Layers, 40.0, p.border),
                ui.text(
                    selected_label(data.selected_count),
                    scale.section,
                    p.text_secondary
                ),
                ui.text(
                    tr("Aktionen der Leiste wirken auf alle ausgewählten Nachrichten."),
                    scale.meta,
                    p.text_tertiary
                ),
            ]
            .spacing(ui.gap(2))
            .align_x(Alignment::Center),
        )
        .id(ids::PREVIEW)
        .center(Length::Fill)
        .style(style::surface(p.background, p.text))
        .into();
    }
    if let Some(c) = data.conversation {
        let account = data
            .account_of(c.entry.folder)
            .map(|a| (a.display_name.as_str(), account_color(ui, a.color)));
        return container(mail_view::conversation(
            ui,
            c,
            account,
            data.now.clone(),
            data.text_menu,
        ))
        .id(ids::PREVIEW)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(style::surface(p.background, p.text))
        .into();
    }
    let content: Element<'a, Message> = match data.preview {
        Some(reader) => {
            let account = reader
                .summary
                .as_ref()
                .and_then(|s| data.account_of(s.folder))
                .map(|a| (a.display_name.as_str(), account_color(ui, a.color)));
            mail_view::view(
                ui,
                reader,
                mail_view::MailCtx {
                    account,
                    now: data.now.clone(),
                    nav: None,
                    monospace: data.monospace,
                    needles: &data.search.needles,
                    contacts: data.contacts,
                    menu: data.text_menu,
                },
                Pane::Preview,
            )
        }
        None => container(
            column![
                ui.icon(Icon::Mail, 40.0, p.border),
                ui.text(tr(NO_SELECTION), scale.section, p.text_secondary),
            ]
            .spacing(ui.gap(2))
            .align_x(Alignment::Center),
        )
        .center(Length::Fill)
        .into(),
    };
    container(content)
        .id(ids::PREVIEW)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(style::surface(p.background, p.text))
        .into()
}

/// Postausgang (M10): wartende und fehlgeschlagene Mails mit „Jetzt senden“, „Bearbeiten“ und
/// „Löschen“.
fn outbox_view<'a>(ui: Ui<'a>, data: &MainData<'a>) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let tz = data.now.time_zone().clone();
    let now = data.now.timestamp().as_second();
    let at = move |ts: i64| {
        jiff::Timestamp::from_second(ts)
            .map(|t| {
                t.to_zoned_datetime(tz.clone())
                    .strftime("%H:%M")
                    .to_string()
            })
            .unwrap_or_default()
    };
    let mut col =
        column![container(ui.text(tr(OUTBOX), scale.section, p.text)).padding([ui.gap(2), 0.0]),]
            .spacing(ui.gap(2));
    for m in data.outbox {
        let (status, color) = if m.sending {
            (tr("Wird gesendet …").to_owned(), p.text_secondary)
        } else if m.permanent {
            (
                trf(
                    "Nicht gesendet: {error}",
                    &[("error", &m.error.as_deref().unwrap_or(""))],
                ),
                p.danger,
            )
        } else if let Some(error) = &m.error {
            (
                trf(
                    "Neuer Versuch um {time} – {error}",
                    &[("time", &at(m.not_before)), ("error", error)],
                ),
                p.warning_text,
            )
        } else if m.not_before > now {
            (
                trf("Wird um {time} gesendet", &[("time", &at(m.not_before))]),
                p.text_secondary,
            )
        } else {
            (tr("Wartet auf den Versand").to_owned(), p.text_secondary)
        };
        let subject = if m.subject.trim().is_empty() {
            tr("(kein Betreff)")
        } else {
            m.subject.as_str()
        };
        let mut buttons = row![].spacing(ui.gap(1)).align_y(Alignment::Center);
        if !m.sending {
            let id = m.id;
            buttons = buttons
                .push(
                    button(ui.text(tr(OUTBOX_SEND_NOW), scale.list_unread, p.on_accent))
                        .padding([ui.gap(1), ui.gap(3)])
                        .on_press(Message::Outbox(OutboxMsg::SendNow(id)))
                        .style(style::primary_button(p, t.radius.medium)),
                )
                .push(
                    button(ui.text(tr(OUTBOX_EDIT), scale.list, p.text))
                        .padding([ui.gap(1), ui.gap(3)])
                        .on_press(Message::Outbox(OutboxMsg::Edit(id)))
                        .style(style::secondary_button(p, t.radius.medium)),
                )
                .push(
                    button(ui.text(tr(OUTBOX_DELETE), scale.list, p.danger))
                        .padding([ui.gap(1), ui.gap(3)])
                        .on_press(Message::Outbox(OutboxMsg::Delete(id)))
                        .style(style::flat_button(p, t.radius.medium)),
                );
        }
        let card = column![
            row![
                ui.text(subject, scale.list_unread, p.text)
                    .width(Length::Fill),
                buttons,
            ]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
            ui.text(m.recipients_text.as_str(), scale.meta, p.text_secondary),
            ui.text(status, scale.meta, color),
        ]
        .spacing(ui.gap(1));
        col = col.push(
            container(card)
                .padding(ui.gap(3))
                .width(Length::Fill)
                .style(style::card(p.background, p.border, t.radius.medium)),
        );
    }
    ui.grip(
        scrollable(container(col).padding([ui.gap(2), ui.gap(4)]))
            .height(Length::Fill)
            .width(Length::Fill),
    )
}
