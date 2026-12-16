//! Einstellungsfenster (vorläufig): Seiten „Darstellung“ (Farbschema, M00) und „Lesen“
//! (als gelesen markieren, M04). Die vollständigen Einstellungen kommen in M14.

use franko_core::settings::{ColorScheme, MarkRead, Settings};
use iced::widget::{button, column, container, row};
use iced::{Alignment, Element, Length};

use super::{Ui, style};
use crate::app::Message;
use crate::icons::Icon;

/// Seiten des Einstellungsfensters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Appearance,
    Reading,
}

/// Beschriftungen der Optionen „Als gelesen markieren“ (auch für Tests).
pub const MARK_READ_OPTIONS: [(&str, MarkRead); 4] = [
    ("Sofort beim Anzeigen", MarkRead::Immediately),
    ("Nach 2 Sekunden", MarkRead::AfterSeconds(2)),
    ("Nach 5 Sekunden", MarkRead::AfterSeconds(5)),
    ("Nie automatisch", MarkRead::Never),
];

/// Inhalt des Einstellungsfensters.
pub fn view<'a>(ui: Ui<'a>, settings: &Settings, page: Page) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let scheme = settings.appearance.color_scheme;
    let mark_read = settings.reading.mark_read;

    let entry = move |icon: Icon, label: &'a str, target: Page| {
        let selected = page == target;
        let color = if selected { p.accent_text } else { p.text };
        button(
            container(
                row![
                    ui.icon(
                        icon,
                        t.size.icon_regular,
                        if selected {
                            p.accent_text
                        } else {
                            p.text_secondary
                        }
                    ),
                    ui.text(
                        label,
                        if selected {
                            scale.list_unread
                        } else {
                            scale.list
                        },
                        color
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
        .on_press(Message::SettingsPage(target))
        .style(style::nav_item(p, selected, t.radius.medium))
    };
    let nav = column![
        container(ui.text("Einstellungen", scale.section, p.text).size(17.0))
            .padding([ui.gap(3), ui.gap(2)]),
        entry(Icon::Monitor, "Darstellung", Page::Appearance),
        entry(Icon::MailOpen, "Lesen", Page::Reading),
    ]
    .spacing(2)
    .padding([0.0, ui.gap(2)]);

    // Eigene Optionszeile statt `radio`: Iceds Radio gibt seine Beschriftung nicht an
    // Widget-Operationen weiter (Tests, später Barrierefreiheit); so ist die ganze Zeile klickbar.
    let option = move |label: &'a str, selected: bool, message: Message| {
        let dot = container(if selected {
            container(iced::widget::space())
                .width(8)
                .height(8)
                .style(style::card(p.accent, p.accent, 4.0))
        } else {
            container(iced::widget::space())
        })
        .center(16)
        .style(style::card(
            p.background,
            if selected { p.accent } else { p.border },
            8.0,
        ));
        button(
            row![dot, ui.text(label, scale.mail_body, p.text)]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
        )
        .padding([ui.gap(0), ui.gap(1)])
        .on_press(message)
        .style(style::flat_button(p, t.radius.small))
    };
    let choice = move |label: &'a str, value: ColorScheme| {
        option(label, value == scheme, Message::ColorSchemeSelected(value))
    };

    let content = match page {
        Page::Appearance => column![
            ui.text("Darstellung", scale.preview_subject, p.text),
            column![
                ui.text("FARBSCHEMA", scale.label, p.text_tertiary),
                choice("Wie das System", ColorScheme::System),
                choice("Hell", ColorScheme::Light),
                choice("Dunkel", ColorScheme::Dark),
            ]
            .spacing(ui.gap(2)),
        ],
        Page::Reading => {
            let mut marks = column![ui.text("ALS GELESEN MARKIEREN", scale.label, p.text_tertiary)]
                .spacing(ui.gap(2));
            for (label, value) in MARK_READ_OPTIONS {
                marks = marks.push(option(
                    label,
                    mark_read == value,
                    Message::MarkReadSelected(value),
                ));
            }
            let font = column![
                ui.text("SCHRIFT FÜR TEXTMAILS", scale.label, p.text_tertiary),
                option(
                    "Proportional",
                    !settings.reading.monospace,
                    Message::MonospaceSelected(false)
                ),
                option(
                    "Feste Zeichenbreite",
                    settings.reading.monospace,
                    Message::MonospaceSelected(true)
                ),
            ]
            .spacing(ui.gap(2));
            column![ui.text("Lesen", scale.preview_subject, p.text), marks, font]
        }
    };
    let page = content
        .push(ui.text(
            "Weitere Einstellungen folgen mit den nächsten Versionen.",
            scale.meta,
            p.text_tertiary,
        ))
        .spacing(ui.gap(4))
        .padding(ui.gap(5));

    row![
        container(nav)
            .width(220)
            .height(Length::Fill)
            .style(style::surface(p.sidebar, p.text)),
        ui.vline(),
        container(page)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(style::surface(p.background, p.text)),
    ]
    .into()
}
