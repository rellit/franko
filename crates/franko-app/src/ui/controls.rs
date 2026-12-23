//! Kleine Bedienelemente für Einstellungsseiten: Ankreuzfeld und Optionszeile als ganze
//! klickbare Zeilen (Iceds `radio`/`checkbox` geben ihre Beschriftung nicht an
//! Widget-Operationen weiter – Tests, Barrierefreiheit).

use iced::widget::{button, container, row};
use iced::{Alignment, Element};

use super::{Ui, style};
use crate::icons::Icon;

/// Ankreuzfeld mit Beschriftung.
pub fn check<'a, M: Clone + 'a>(
    ui: Ui<'a>,
    label: &'a str,
    on: bool,
    message: M,
) -> Element<'a, M> {
    let p = ui.p;
    let t = ui.t;
    let mark: Element<'a, M> = if on {
        ui.icon(Icon::Check, 12.0, p.on_accent).into()
    } else {
        iced::widget::space().into()
    };
    let boxed = container(mark).center(16).style(style::card(
        if on { p.accent } else { p.background },
        if on { p.accent } else { p.border },
        4.0,
    ));
    button(
        row![boxed, ui.text(label, t.typography.scale.mail_body, p.text)]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
    )
    .padding([ui.gap(0), ui.gap(1)])
    .on_press(message)
    .style(style::flat_button(p, t.radius.small))
    .into()
}

/// Ankreuzfeld, das sich gerade nicht wählen lässt (ausgegraut).
pub fn check_disabled<'a, M: Clone + 'a>(ui: Ui<'a>, label: &'a str) -> Element<'a, M> {
    let p = ui.p;
    let t = ui.t;
    let boxed = container(iced::widget::space())
        .center(16)
        .style(style::card(p.field, p.border, 4.0));
    button(
        row![
            boxed,
            ui.text(label, t.typography.scale.mail_body, p.text_tertiary)
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center),
    )
    .padding([ui.gap(0), ui.gap(1)])
    .style(style::flat_button(p, t.radius.small))
    .into()
}

/// Optionszeile (wie ein Radio-Knopf) mit Beschriftung.
pub fn option<'a, M: Clone + 'a>(
    ui: Ui<'a>,
    label: &'a str,
    selected: bool,
    message: M,
) -> Element<'a, M> {
    let p = ui.p;
    let t = ui.t;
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
        row![dot, ui.text(label, t.typography.scale.mail_body, p.text)]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
    )
    .padding([ui.gap(0), ui.gap(1)])
    .on_press(message)
    .style(style::flat_button(p, t.radius.small))
    .into()
}
