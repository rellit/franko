//! Hauptfenster: Ordnerleiste, Aktionsleiste, Liste, Vorschau.
//!
//! Stand M02: Layout nach `docs/design/screens/franko-hauptfenster-hell.png`, Konten in der
//! Ordnerleiste; Ordner und Mails folgen in M03. Die Bereiche tragen feste Widget-IDs, damit Tests
//! sie finden.

use franko_core::account::Account;
use iced::widget::{Space, button, column, container, row, scrollable};
use iced::{Alignment, Element, Length};

use super::{Ui, style};
use crate::app::Message;
use crate::icons::Icon;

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

/// Was das Hauptfenster anzeigt.
#[derive(Clone, Copy)]
pub struct MainData<'a> {
    pub accounts: &'a [Account],
    /// Hinweis unten in der Ordnerleiste, z. B. „Kein Schlüsselbund“.
    pub note: Option<&'a str>,
}

/// Das ganze Hauptfenster.
pub fn view<'a>(ui: Ui<'a>, data: MainData<'a>) -> Element<'a, Message> {
    let right = column![
        toolbar(ui),
        ui.hline(),
        row![list(ui), ui.vline(), preview(ui)].height(Length::Fill),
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

    let entry = move |icon: Icon, label: &'a str, selected: bool| {
        let color = if selected {
            p.accent_text
        } else {
            p.text_secondary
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
        entry(Icon::Inbox, "Posteingang", true),
        entry(Icon::Send, "Gesendet", false),
        entry(Icon::FilePenLine, "Entwürfe", false),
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
            let dot = container(Space::new())
                .width(8)
                .height(8)
                .style(style::card(
                    account_color(ui, account.color),
                    account_color(ui, account.color),
                    4.0,
                ));
            col = col.push(
                container(
                    row![
                        dot,
                        ui.text(account.display_name.as_str(), scale.list, p.text)
                    ]
                    .spacing(ui.gap(2))
                    .align_y(Alignment::Center),
                )
                .center_y(t.size.folder_row)
                .padding([0.0, ui.gap(2)]),
            );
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
        shared,
        accounts,
        Space::new().height(Length::Fill),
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

fn list<'a>(ui: Ui<'a>) -> Element<'a, Message> {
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

    let empty = column![
        ui.text(EMPTY_LIST_TEXT, scale.section, p.text_secondary),
        ui.text(
            "Sobald ein Konto eingerichtet ist, erscheinen hier die Mails.",
            scale.meta,
            p.text_tertiary
        ),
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
