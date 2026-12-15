//! Einstellungsfenster (vorläufig, M00): nur die Seite „Darstellung“ mit dem Farbschema.
//! Die vollständigen Einstellungen kommen in M14.

use franko_core::settings::ColorScheme;
use iced::widget::{button, column, container, row};
use iced::{Alignment, Element, Length};

use super::{Ui, style};
use crate::app::Message;
use crate::icons::Icon;

/// Inhalt des Einstellungsfensters.
pub fn view<'a>(ui: Ui<'a>, scheme: ColorScheme) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;

    let nav = column![
        container(ui.text("Einstellungen", scale.section, p.text).size(17.0))
            .padding([ui.gap(3), ui.gap(2)]),
        button(
            container(
                row![
                    ui.icon(Icon::Monitor, t.size.icon_regular, p.accent_text),
                    ui.text("Darstellung", scale.list_unread, p.accent_text),
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            )
            .center_y(Length::Fill),
        )
        .width(Length::Fill)
        .height(t.size.folder_row)
        .padding([0.0, ui.gap(2)])
        .on_press(Message::Noop)
        .style(style::nav_item(p, true, t.radius.medium)),
    ]
    .padding([0.0, ui.gap(2)]);

    // Eigene Optionszeile statt `radio`: Iceds Radio gibt seine Beschriftung nicht an
    // Widget-Operationen weiter (Tests, später Barrierefreiheit); so ist die ganze Zeile klickbar.
    let choice = move |label: &'a str, value: ColorScheme| {
        let selected = value == scheme;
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
        .on_press(Message::ColorSchemeSelected(value))
        .style(style::flat_button(p, t.radius.small))
    };

    let page = column![
        ui.text("Darstellung", scale.preview_subject, p.text),
        column![
            ui.text("FARBSCHEMA", scale.label, p.text_tertiary),
            choice("Wie das System", ColorScheme::System),
            choice("Hell", ColorScheme::Light),
            choice("Dunkel", ColorScheme::Dark),
        ]
        .spacing(ui.gap(2)),
        ui.text(
            "Weitere Einstellungen folgen mit den nächsten Versionen.",
            scale.meta,
            p.text_tertiary
        ),
    ]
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
