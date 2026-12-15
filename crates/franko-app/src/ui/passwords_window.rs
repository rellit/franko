//! Fenster „Passwörter eingeben“: erscheint beim Start, wenn kein Schlüsselbund verfügbar ist.
//! Die Passwörter gelten dann nur bis zum Beenden.

use franko_core::account::AccountId;
use iced::widget::{Space, button, column, container, row, scrollable, text_input};
use iced::{Alignment, Element, Length};
use zeroize::Zeroize;

use super::{Ui, style};
use crate::app::Message;
use crate::icons::Icon;

/// Ein Konto, dessen Passwort abgefragt wird.
#[derive(Debug)]
pub struct PasswordEntry {
    pub account: AccountId,
    pub label: String,
    pub value: String,
}

impl Drop for PasswordEntry {
    fn drop(&mut self) {
        self.value.zeroize();
    }
}

/// Inhalt des Fensters.
#[derive(Debug, Default)]
pub struct PasswordPrompt {
    pub entries: Vec<PasswordEntry>,
    /// Warum es keinen Schlüsselbund gibt.
    pub reason: String,
}

pub const SUBMIT_BUTTON: &str = "Übernehmen";

pub fn view<'a>(ui: Ui<'a>, prompt: &'a PasswordPrompt) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let mut fields = column![].spacing(ui.gap(3));
    for (i, entry) in prompt.entries.iter().enumerate() {
        fields = fields.push(
            column![
                ui.text(entry.label.as_str(), scale.meta, p.text_secondary),
                text_input("Passwort", &entry.value)
                    .id(format!("passwort-{i}"))
                    .secure(true)
                    .on_input(move |v| Message::PasswordEdited(i, v))
                    .on_submit(Message::PasswordsSubmit)
                    .padding([ui.gap(1) + 2.0, ui.gap(2)])
                    .size(scale.mail_body.size)
                    .style(style::input(p, t.radius.medium)),
            ]
            .spacing(ui.gap(0)),
        );
    }
    let body = column![
        row![
            ui.icon(Icon::KeyRound, t.size.icon_regular + 4.0, p.warning_text),
            ui.text(
                "Kein Schlüsselbund verfügbar",
                scale.preview_subject,
                p.text
            ),
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center),
        ui.text(
            "Franko kann Passwörter nur im Schlüsselbund deines Systems dauerhaft speichern. \
             Gib sie für diese Sitzung ein – Franko behält sie nur im Arbeitsspeicher.",
            scale.mail_body,
            p.text_secondary
        ),
        ui.text(prompt.reason.as_str(), scale.meta, p.text_tertiary),
        fields,
    ]
    .spacing(ui.gap(4))
    .padding(ui.gap(5));
    let footer = row![
        Space::new().width(Length::Fill),
        button(ui.text(SUBMIT_BUTTON, scale.section, p.on_accent))
            .padding([ui.gap(1) + 2.0, ui.gap(4)])
            .on_press(Message::PasswordsSubmit)
            .style(style::primary_button(p, t.radius.medium)),
    ];
    container(column![
        scrollable(body).height(Length::Fill),
        ui.hline(),
        container(footer).padding([ui.gap(3), ui.gap(5)]),
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .style(style::surface(p.background, p.text))
    .into()
}
