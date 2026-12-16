//! Hauptfenster: Ordnerleiste, Aktionsleiste, Liste, Vorschau.
//!
//! Layout nach `docs/design/screens/franko-hauptfenster-hell.png`. Ordnerleiste mit gemeinsamen
//! Ansichten und je Konto dem Ordnerbaum (M03); Auswahl lädt die virtualisierte Liste, die
//! ausgewählte Mail steht in der Vorschau (M04). Die Bereiche tragen feste Widget-IDs, damit
//! Tests sie finden.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

use franko_core::account::{Account, AccountId};
use franko_core::roles::SpecialRole;
use franko_store::{Folder, FolderId, MessageSummary, SortKey};
use iced::widget::{Space, button, column, container, mouse_area, pick_list, row, scrollable};
use iced::{Alignment, Element, Length, mouse};
use jiff::ZonedDateTime;

use super::{Ui, mail_view, style, virtual_list};
use crate::app::{Message, Pane, RoleMsg, ThreadMsg};
use crate::dates;
use crate::folders::{self, AccountRoles, Role, TreeItem};
use crate::icons::Icon;
use crate::reader::{Conversation, Filter, ListState, Reader, Source, ThreadEntry, is_thread};
use crate::sync::SyncStatus;

/// Text der leeren Liste (auch für Tests).
pub const EMPTY_LIST_TEXT: &str = "Keine Nachrichten";

/// Widget-IDs der Bereiche.
pub mod ids {
    pub const FOLDER_PANE: &str = "ordnerleiste";
    pub const TOOLBAR: &str = "aktionsleiste";
    pub const LIST: &str = "liste";
    /// Das `scrollable` der Nachrichtenliste.
    pub const LIST_SCROLL: &str = "liste-zeilen";
    pub const PREVIEW: &str = "vorschau";
}

/// Beschriftung des Knopfs „Konto hinzufügen“ (Tooltip, Tests).
pub const ADD_ACCOUNT: &str = "Konto hinzufügen";

/// Beschriftung des Knopfs bei abgelehnter Anmeldung (Tests).
pub const ENTER_PASSWORD: &str = "Passwort eingeben";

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
    format!("{n} neu")
}

/// Was das Hauptfenster anzeigt.
pub struct MainData<'a> {
    pub accounts: &'a [Account],
    /// Hinweis unten in der Ordnerleiste, z. B. „Kein Schlüsselbund“.
    pub note: Option<&'a str>,
    /// Ordner je Konto aus dem Cache.
    pub folders: &'a BTreeMap<AccountId, Vec<Folder>>,
    pub status: &'a BTreeMap<AccountId, SyncStatus>,
    pub collapsed: &'a BTreeSet<AccountId>,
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
    pub shared_roles: &'a [SpecialRole],
    /// Ordner → Anzeigename (Etikett des Quellordners).
    pub folder_names: &'a HashMap<FolderId, String>,
    /// Liste zeigt das Etikett des Quellordners (Rolle mit mehreren Quellen).
    pub labels: bool,
    /// Ordner → Index des Kontos in `accounts` (Kontostreifen, Konto-Chip).
    pub folder_account: &'a HashMap<FolderId, usize>,
    pub now: ZonedDateTime,
    /// Textmails in fester Zeichenbreite.
    pub monospace: bool,
}

impl<'a> MainData<'a> {
    fn account_of(&self, folder: FolderId) -> Option<&'a Account> {
        self.folder_account
            .get(&folder)
            .and_then(|i| self.accounts.get(*i))
    }
}

/// Name einer gemeinsamen Ansicht.
pub fn role_title(role: Role) -> &'static str {
    match role {
        Role::Inbox => "Posteingang",
        Role::Drafts => "Entwürfe",
        Role::Sent => "Gesendet",
        Role::Archive => "Archiv",
        Role::Junk => "Spam",
        Role::Trash => "Papierkorb",
        Role::All => "Alle Nachrichten",
        Role::Flagged => "Markiert",
        Role::Other => "Ordner",
    }
}

/// Sortierung in der Auswahlliste.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortChoice(pub SortKey);

impl fmt::Display for SortChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            SortKey::Date => "Datum",
            SortKey::From => "Absender",
            SortKey::Subject => "Betreff",
            SortKey::Size => "Größe",
        })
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
pub fn view<'a>(ui: Ui<'a>, data: MainData<'a>) -> Element<'a, Message> {
    let right = column![
        toolbar(ui, data.preview.is_some()),
        ui.hline(),
        row![list(ui, &data), ui.vline(), preview(ui, &data)].height(Length::Fill),
    ];
    row![folder_pane(ui, &data), ui.vline(), right]
        .height(Length::Fill)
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

fn folder_pane<'a>(ui: Ui<'a>, data: &MainData<'a>) -> Element<'a, Message> {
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
                    ui.text(
                        label,
                        if selected {
                            scale.list_unread
                        } else {
                            scale.list
                        },
                        if selected { p.accent_text } else { p.text }
                    )
                    .width(Length::Fill),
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
        .style(style::nav_item(p, selected, t.radius.medium))
    };

    let current = data.list.source;
    // Rollen summieren über alle Quellordner aller Konten.
    let role_unseen = |role: Role| -> u32 {
        data.accounts
            .iter()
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
    let mut shared = column![
        container(ui.text("GEMEINSAM", scale.label, p.text_tertiary))
            .padding([ui.gap(1), ui.gap(2)]),
    ]
    .spacing(2);
    let shared_list: Vec<Role> = std::iter::once(Role::Inbox)
        .chain(data.shared_roles.iter().map(|r| Role::from(*r)))
        .collect();
    for role in shared_list {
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
                current == source,
                unread,
            )
            .into(),
        ));
    }

    let accounts: Element<'a, Message> = if data.accounts.is_empty() {
        container(ui.text("Noch kein Konto eingerichtet.", scale.meta, p.text_tertiary))
            .padding([ui.gap(2), ui.gap(2)])
            .into()
    } else {
        let mut col = column![
            container(ui.text("KONTEN", scale.label, p.text_tertiary))
                .padding([ui.gap(1), ui.gap(2)])
        ]
        .spacing(2);
        for (index, account) in data.accounts.iter().enumerate() {
            col = col.push(account_section(ui, index, account, data));
        }
        container(col).padding([ui.gap(2), 0.0]).into()
    };
    let note: Element<'a, Message> = match data.note {
        Some(text) => container(
            row![
                ui.icon(Icon::KeyRound, t.size.icon_small, p.warning_text),
                ui.text(text, scale.meta, p.warning_text)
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
            "Einstellungen",
        ),
        ui.tip(
            button(ui.icon(Icon::Plus, t.size.icon_regular, p.text_secondary))
                .padding(ui.gap(1) + 2.0)
                .on_press(Message::OpenAccountWizard)
                .style(style::flat_button(p, t.radius.small)),
            ADD_ACCOUNT,
        ),
    ]
    .spacing(ui.gap(1));

    let content = column![
        container(brand).padding([ui.gap(3), ui.gap(1)]),
        scrollable(column![shared, accounts]).height(Length::Fill),
        note,
        ui.hline(),
        container(footer).padding([ui.gap(2), 0.0]),
    ]
    .padding([0.0, ui.gap(2)]);

    container(content)
        .id(ids::FOLDER_PANE)
        .width(t.size.sidebar_width)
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
    let collapsed = data.collapsed.contains(&account.id);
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
    let head = button(
        container(
            row![
                dot,
                ui.text(account.display_name.as_str(), scale.list_unread, p.text)
                    .width(Length::Fill),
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
    .style(style::nav_item(p, false, t.radius.medium));
    let head = mouse_area(head).on_right_press(Message::Roles(RoleMsg::Menu(Some(index))));
    let mut col = column![head].spacing(2);
    if data.account_menu == Some(index) {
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
        col = col.push(
            container(
                column![
                    item(
                        MENU_SPECIAL_FOLDERS,
                        None,
                        Message::Roles(RoleMsg::Open(index))
                    ),
                    item(
                        MENU_ALL_FOLDERS,
                        Some(account.folders.show_all),
                        Message::Roles(RoleMsg::ShowAll(index))
                    ),
                ]
                .spacing(2),
            )
            .padding(ui.gap(1))
            .width(Length::Fill)
            .style(style::card(p.background, p.border, t.radius.medium)),
        );
    }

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
                button(ui.text(ENTER_PASSWORD, scale.meta, p.accent_text))
                    .padding([2.0, ui.gap(1)])
                    .on_press(Message::AskPassword(account.id.clone()))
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
    for item in folders::account_tree(list, roles, &account.folders) {
        let (icon_role, label, source, selectable, unseen, depth, several) = match &item {
            TreeItem::Role { role, sources } => (
                *role,
                role_title(*role).to_owned(),
                Source::Role(index, *role),
                true,
                item.unseen(),
                0,
                sources.len() > 1,
            ),
            TreeItem::Folder { folder, depth } => (
                roles.role_of(folder),
                folder.display_name(),
                Source::Folder(folder.id),
                folder.info.selectable,
                folder.unseen,
                *depth,
                false,
            ),
        };
        let unread = unseen > 0 && selectable;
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
                SEVERAL_SOURCES,
            )
        } else {
            Space::new().width(0).into()
        };
        let indent = ui.gap(3) * depth as f32;
        let selected = data.list.source == source;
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
                    ui.text(
                        label,
                        if unread || selected {
                            scale.list_unread
                        } else {
                            scale.list
                        },
                        label_color
                    ),
                    layers,
                    Space::new().width(Length::Fill),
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
        .style(style::nav_item(p, selected, t.radius.medium));
        col = col.push(if selectable {
            with_menu(
                ui,
                data,
                source,
                entry.on_press(Message::SelectSource(source)).into(),
            )
        } else {
            entry.into()
        });
    }
    col.into()
}

/// Eintrag der Ordnerleiste mit Kontextmenü (Rechtsklick); das Menü erscheint direkt darunter.
fn with_menu<'a>(
    ui: Ui<'a>,
    data: &MainData<'a>,
    source: Source,
    entry: Element<'a, Message>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let area = mouse_area(entry).on_right_press(Message::Thread(ThreadMsg::Menu(Some(source))));
    if data.folder_menu != Some(source) {
        return area.into();
    }
    let check: Element<'a, Message> = if data.threads_on {
        ui.icon(Icon::Check, t.size.icon_small, p.accent_text)
            .into()
    } else {
        Space::new().width(t.size.icon_small).into()
    };
    let item = button(
        row![check, ui.text(MENU_THREADS, scale.list, p.text)]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([ui.gap(1), ui.gap(2)])
    .on_press(Message::Thread(ThreadMsg::ToggleSource(source)))
    .style(style::flat_button(p, t.radius.small));
    let menu = container(item)
        .padding(ui.gap(1))
        .width(Length::Fill)
        .style(style::card(p.background, p.border, t.radius.medium));
    column![area, menu].spacing(2).into()
}

fn toolbar<'a>(ui: Ui<'a>, has_mail: bool) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let icon_size = t.size.icon_regular;

    let tool = move |icon: Icon, label: &'a str| -> Element<'a, Message> {
        ui.tip(
            button(ui.icon(icon, icon_size, p.text_tertiary))
                .padding(ui.gap(1) + 2.0)
                .style(style::flat_button(p, t.radius.small)),
            label,
        )
    };
    let separator = move || {
        container(Space::new())
            .width(1)
            .height(t.size.icon_regular + 6.0)
            .style(style::fill(p.border))
    };

    let new_mail = button(
        row![
            ui.icon(Icon::SquarePen, icon_size, p.on_accent),
            ui.text("Neu", scale.section, p.on_accent),
        ]
        .spacing(ui.gap(1) + 2.0)
        .align_y(Alignment::Center),
    )
    .padding([ui.gap(1) + 2.0, ui.gap(3)])
    .style(style::primary_button(p, t.radius.medium));

    let spam = button(
        row![
            ui.icon(Icon::ShieldAlert, icon_size, p.text_tertiary),
            ui.text("Spam", scale.list, p.text_tertiary),
        ]
        .spacing(ui.gap(1) + 2.0)
        .align_y(Alignment::Center),
    )
    .padding(ui.gap(1) + 2.0)
    .style(style::flat_button(p, t.radius.small));

    let search = container(
        row![
            ui.icon(Icon::Search, t.size.icon_small, p.text_tertiary),
            ui.text("Suchen", scale.list, p.text_tertiary),
            Space::new().width(Length::Fill),
            ui.text("Strg F", scale.meta, p.text_tertiary),
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center),
    )
    .padding([ui.gap(1) + 2.0, ui.gap(2)])
    .width(320)
    .style(style::field(p, t.radius.medium));

    let bar = row![
        new_mail,
        separator(),
        tool(Icon::Reply, "Antworten"),
        tool(Icon::ReplyAll, "Allen antworten"),
        tool(Icon::Forward, "Weiterleiten"),
        separator(),
        tool(Icon::Archive, "Archivieren"),
        ui.tip(spam, "Spam"),
        tool(Icon::Trash2, "Löschen"),
        separator(),
        ui.tip(
            button(ui.icon(
                Icon::MailOpen,
                icon_size,
                if has_mail {
                    p.text_secondary
                } else {
                    p.text_tertiary
                }
            ))
            .padding(ui.gap(1) + 2.0)
            .on_press_maybe(has_mail.then_some(Message::ToggleSeen))
            .style(style::flat_button(p, t.radius.small)),
            "Gelesen umschalten (M)",
        ),
        tool(Icon::Star, "Markieren"),
        tool(Icon::Ellipsis, "Weitere Aktionen"),
        Space::new().width(Length::Fill),
        search,
    ]
    .spacing(ui.gap(1))
    .align_y(Alignment::Center);

    container(bar)
        .id(ids::TOOLBAR)
        .padding([0.0, ui.gap(3)])
        .center_y(t.size.toolbar_height)
        .width(Length::Fill)
        .style(style::surface(p.background, p.text))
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

    let header = row![
        ui.text(data.title.clone(), scale.section, p.text)
            .size(17.0)
            .width(Length::Fill)
            .wrapping(iced::widget::text::Wrapping::None),
        chip(FILTER_ALL, !state.has_filter(), Message::ClearFilters),
        chip(
            FILTER_UNREAD,
            q.unread,
            Message::ToggleFilter(Filter::Unread)
        ),
        chip(
            FILTER_FLAGGED,
            q.flagged,
            Message::ToggleFilter(Filter::Flagged)
        ),
        chip(
            FILTER_ATTACHMENTS,
            q.attachments,
            Message::ToggleFilter(Filter::Attachments)
        ),
    ]
    .spacing(2)
    .align_y(Alignment::Center);

    let count = state.ids.len();
    let messages = state.count;
    let sort = row![
        ui.text(
            if state.loaded {
                format!(
                    "{} {}",
                    messages,
                    if messages == 1 {
                        "Nachricht"
                    } else {
                        "Nachrichten"
                    }
                )
            } else {
                String::new()
            },
            scale.meta,
            p.text_tertiary
        )
        .width(Length::Fill),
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
            "Reihenfolge umkehren",
        ),
    ]
    .spacing(ui.gap(1))
    .align_y(Alignment::Center);

    let rows: Element<'a, Message> = if count == 0 {
        let hint: Element<'a, Message> = if data.accounts.is_empty() {
            ui.text(
                "Sobald ein Konto eingerichtet ist, erscheinen hier die Mails.",
                scale.meta,
                p.text_tertiary,
            )
            .into()
        } else {
            Space::new().into()
        };
        let label = if state.loaded || data.accounts.is_empty() {
            EMPTY_LIST_TEXT
        } else {
            "Wird geladen …"
        };
        let empty = column![ui.text(label, scale.section, p.text_secondary), hint,]
            .spacing(ui.gap(1))
            .align_x(Alignment::Center);
        scrollable(container(empty).center_x(Length::Fill).padding(ui.gap(5)))
            .height(Length::Fill)
            .into()
    } else {
        let row_height = t.size.list_row_two_line;
        let range = state.range(row_height);
        let shared = matches!(state.source, Source::Shared(_));
        let rows = state.ids[range.clone()].iter().map(move |id| {
            let selected = state.selected == Some(*id);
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
        if state.has_offsets() {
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
        }
    };

    let body = column![
        container(header).padding([ui.gap(3), ui.gap(3)]),
        container(sort).padding([0.0, ui.gap(3)]),
        container(Space::new()).height(ui.gap(1)),
        ui.hline(),
        container(rows).height(Length::Fill),
    ];

    container(body)
        .id(ids::LIST)
        .width(t.size.list_width)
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
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let height = t.size.list_row_two_line;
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
        "(unbekannt)"
    } else {
        m.from_text.as_str()
    };
    let subject = if m.subject_text.trim().is_empty() {
        "(kein Betreff)"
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
    let weight = if unread {
        scale.list_unread
    } else {
        scale.list
    };
    let lines = column![
        row![
            ui.text(from, weight, p.text)
                .width(Length::Fill)
                .wrapping(iced::widget::text::Wrapping::None),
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
            ui.text(
                subject,
                scale.list,
                if unread { p.text } else { p.text_secondary }
            )
            .width(Length::Fill)
            .wrapping(iced::widget::text::Wrapping::None),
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
    .on_press(Message::SelectMessage(id))
    .on_double_click(Message::OpenWindow(id))
    .interaction(mouse::Interaction::Pointer)
    .into()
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
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let height = t.size.list_row_two_line;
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
        "(kein Betreff)"
    } else {
        entry.subject.as_str()
    };
    let lines = column![
        row![
            chevron,
            ui.text(names, weight, p.text)
                .wrapping(iced::widget::text::Wrapping::None),
            badge,
            fresh,
            Space::new().width(Length::Fill),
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
            ui.text(
                subject,
                scale.list,
                if unread { p.text } else { p.text_secondary }
            )
            .width(Length::Fill)
            .wrapping(iced::widget::text::Wrapping::None),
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
        ME_TITLE
    } else if m.from_text.is_empty() {
        "(unbekannt)"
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
            row![
                who,
                Space::new().width(Length::Fill),
                ui.text(date, scale.meta, p.text_tertiary)
            ]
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

/// Markierung „Gesendet“ für eigene Antworten.
pub fn sent_tag<'a>(ui: Ui<'a>) -> Element<'a, Message> {
    let p = ui.p;
    container(ui.text(SENT_TAG, ui.t.typography.scale.meta, p.text_secondary))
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
    .on_press(Message::SelectMessage(key))
    .on_double_click(Message::OpenWindow(key))
    .interaction(mouse::Interaction::Pointer)
    .into()
}

fn preview<'a>(ui: Ui<'a>, data: &MainData<'a>) -> Element<'a, Message> {
    let p = ui.p;
    let scale = &ui.t.typography.scale;
    if let Some(c) = data.conversation {
        let account = data
            .account_of(c.entry.folder)
            .map(|a| (a.display_name.as_str(), account_color(ui, a.color)));
        return container(mail_view::conversation(ui, c, account, data.now.clone()))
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
                },
                Pane::Preview,
            )
        }
        None => container(
            column![
                ui.icon(Icon::Mail, 40.0, p.border),
                ui.text(NO_SELECTION, scale.section, p.text_secondary),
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
