//! Hauptfenster: Ordnerleiste, Aktionsleiste, Liste, Vorschau.
//!
//! Stand M03: Layout nach `docs/design/screens/franko-hauptfenster-hell.png`; je Konto die
//! abonnierten Ordner aus dem Cache mit Ungelesen-Zählern und Verbindungszustand. Auswahl, Liste
//! und Vorschau folgen in M04. Die Bereiche tragen feste Widget-IDs, damit Tests sie finden.

use std::collections::BTreeMap;

use franko_core::account::{Account, AccountId};
use franko_store::Folder;
use iced::widget::{Space, button, column, container, row, scrollable};
use iced::{Alignment, Element, Length};

use super::{Ui, style};
use crate::app::Message;
use crate::folders::{self, Role};
use crate::icons::Icon;
use crate::sync::SyncStatus;

/// Text der leeren Liste (auch für Tests).
pub const EMPTY_LIST_TEXT: &str = "Keine Nachrichten";

/// Widget-IDs der vier Bereiche.
pub mod ids {
    pub const FOLDER_PANE: &str = "ordnerleiste";
    pub const TOOLBAR: &str = "aktionsleiste";
    pub const LIST: &str = "liste";
    pub const PREVIEW: &str = "vorschau";
}

/// Beschriftung des Knopfs „Konto hinzufügen“ (Tooltip, Tests).
pub const ADD_ACCOUNT: &str = "Konto hinzufügen";

/// Beschriftung des Knopfs bei abgelehnter Anmeldung (Tests).
pub const ENTER_PASSWORD: &str = "Passwort eingeben";

/// Was das Hauptfenster anzeigt.
#[derive(Clone, Copy)]
pub struct MainData<'a> {
    pub accounts: &'a [Account],
    /// Hinweis unten in der Ordnerleiste, z. B. „Kein Schlüsselbund“.
    pub note: Option<&'a str>,
    /// Ordner je Konto aus dem Cache.
    pub folders: &'a BTreeMap<AccountId, Vec<Folder>>,
    pub status: &'a BTreeMap<AccountId, SyncStatus>,
}

fn role_icon(role: Role) -> Icon {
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
        toolbar(ui),
        ui.hline(),
        row![list(ui, data.accounts.is_empty()), ui.vline(), preview(ui)].height(Length::Fill),
    ];
    row![folder_pane(ui, data), ui.vline(), right]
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

fn folder_pane<'a>(ui: Ui<'a>, data: MainData<'a>) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;

    let logo = container(ui.icon(Icon::Mail, t.size.icon_regular, p.on_accent))
        .center(t.size.min_target - 4.0)
        .style(style::card(p.accent, p.accent, t.radius.medium));
    let brand = row![logo, ui.text("Franko", scale.section, p.text).size(17.0)]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center);

    let entry = move |icon: Icon, label: &'a str, selected: bool, unread: u32| {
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
        .style(style::nav_item(p, selected, t.radius.medium))
    };

    let shared = column![
        container(ui.text("GEMEINSAM", scale.label, p.text_tertiary))
            .padding([ui.gap(1), ui.gap(2)]),
        entry(
            Icon::Inbox,
            "Posteingang",
            true,
            data.folders
                .values()
                .map(|f| folders::inbox_unseen(f))
                .sum()
        ),
        entry(Icon::Send, "Gesendet", false, 0),
        entry(Icon::FilePenLine, "Entwürfe", false, 0),
    ]
    .spacing(2);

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
        for account in data.accounts {
            col = col.push(account_section(ui, account, data));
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
    account: &'a Account,
    data: MainData<'a>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let color = account_color(ui, account.color);
    let dot = container(Space::new())
        .width(8)
        .height(8)
        .style(style::card(color, color, 4.0));
    let head = container(
        row![
            dot,
            ui.text(account.display_name.as_str(), scale.list_unread, p.text)
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center),
    )
    .center_y(t.size.folder_row)
    .padding([0.0, ui.gap(2)]);
    let mut col = column![head].spacing(2);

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
    for folder in folders::visible_tree(list) {
        let role = folders::role(folder);
        let selectable = folder.info.selectable;
        let unread = folder.unseen > 0 && selectable;
        let name_color = if selectable { p.text } else { p.text_tertiary };
        let icon_color = if selectable {
            p.text_secondary
        } else {
            p.text_tertiary
        };
        let count: Element<'a, Message> = if unread {
            ui.text(
                folders::counter(folder.unseen),
                scale.list_unread,
                p.accent_text,
            )
            .into()
        } else {
            Space::new().into()
        };
        let indent = ui.gap(3) * folder.depth() as f32;
        col = col.push(
            container(
                row![
                    Space::new().width(indent),
                    ui.icon(role_icon(role), t.size.icon_regular, icon_color),
                    ui.text(
                        folder.display_name(),
                        if unread {
                            scale.list_unread
                        } else {
                            scale.list
                        },
                        name_color
                    )
                    .width(Length::Fill),
                    count,
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            )
            .center_y(t.size.folder_row)
            .padding([0.0, ui.gap(2)]),
        );
    }
    col.into()
}

fn toolbar<'a>(ui: Ui<'a>) -> Element<'a, Message> {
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
        tool(Icon::MailOpen, "Gelesen"),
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

fn list<'a>(ui: Ui<'a>, no_account: bool) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;

    let chip = move |label: &'a str, selected: bool| {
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
        .padding([ui.gap(1), ui.gap(2)])
        .style(style::chip(p, selected))
    };

    let header = row![
        ui.text("Posteingang", scale.section, p.text).size(17.0),
        Space::new().width(Length::Fill),
        chip("Alle", true),
        chip("Ungelesen", false),
        chip("Markiert", false),
        chip("Anhang", false),
    ]
    .spacing(ui.gap(0))
    .align_y(Alignment::Center);

    let hint: Element<'a, Message> = if no_account {
        ui.text(
            "Sobald ein Konto eingerichtet ist, erscheinen hier die Mails.",
            scale.meta,
            p.text_tertiary,
        )
        .into()
    } else {
        Space::new().into()
    };
    let empty = column![
        ui.text(EMPTY_LIST_TEXT, scale.section, p.text_secondary),
        hint,
    ]
    .spacing(ui.gap(1))
    .align_x(Alignment::Center);

    let body = column![
        container(header).padding([ui.gap(3), ui.gap(3)]),
        ui.hline(),
        container(scrollable(
            container(empty).center_x(Length::Fill).padding(ui.gap(5))
        ))
        .height(Length::Fill),
    ];

    container(body)
        .id(ids::LIST)
        .width(t.size.list_width)
        .height(Length::Fill)
        .style(style::surface(p.background, p.text))
        .into()
}

fn preview<'a>(ui: Ui<'a>) -> Element<'a, Message> {
    let p = ui.p;
    let scale = &ui.t.typography.scale;
    let empty = column![
        ui.icon(Icon::Mail, 40.0, p.border),
        ui.text(
            "Keine Nachricht ausgewählt",
            scale.section,
            p.text_secondary
        ),
    ]
    .spacing(ui.gap(2))
    .align_x(Alignment::Center);

    container(empty)
        .id(ids::PREVIEW)
        .center(Length::Fill)
        .style(style::surface(p.background, p.text))
        .into()
}
