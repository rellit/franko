//! Abschnitt „Benutzerwörterbuch“ auf der Einstellungsseite „Schreiben“ (M11): Wörter, die die
//! Rechtschreibprüfung nie markiert – ansehen, hinzufügen, entfernen mit Rückgängig.

use franko_core::i18n::{tr, trf};
use iced::widget::{Space, button, column, container, row, text_input};
use iced::{Alignment, Element, Length};

use super::{Ui, style};
use crate::app::Message;
use crate::app::spell::{Spell, SpellMsg};

pub const TITLE: &str = "BENUTZERWÖRTERBUCH";
pub const HINT: &str = "Wörter, die Franko nie als Fehler markiert – auf allen Systemen gleich.";
pub const PLACEHOLDER: &str = "Wort hinzufügen";
pub const ADD: &str = "Hinzufügen";
pub const REMOVE: &str = "Entfernen";
pub const UNDO: &str = "Rückgängig";
pub const EMPTY: &str =
    "Noch keine Wörter. Im Verfassen-Fenster nimmt ein Rechtsklick auf ein markiertes Wort es auf.";

/// Id des Eingabefelds (Tests, Fokus).
pub const INPUT_ID: &str = "woerterbuch-eingabe";

fn msg(m: SpellMsg) -> Message {
    Message::Spell(m)
}

pub fn view<'a>(ui: Ui<'a>, spell: &'a Spell) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;

    let adding = !spell.word_input.trim().is_empty();
    let add_row = row![
        text_input(tr(PLACEHOLDER), &spell.word_input)
            .id(INPUT_ID)
            .on_input(|v| msg(SpellMsg::WordInput(v)))
            .on_submit(msg(SpellMsg::WordAdd))
            .padding([ui.gap(1) + 2.0, ui.gap(2)])
            .size(scale.mail_body.size)
            .style(style::input(p, t.radius.medium))
            .width(Length::Fill),
        button(ui.text(tr(ADD), scale.list, p.text))
            .padding([ui.gap(1) + 2.0, ui.gap(3)])
            .on_press_maybe(adding.then(|| msg(SpellMsg::WordAdd)))
            .style(style::secondary_button(p, t.radius.medium)),
    ]
    .spacing(ui.gap(2))
    .align_y(Alignment::Center);

    let mut section = column![
        ui.text(tr(TITLE), scale.label, p.text_tertiary),
        ui.text(tr(HINT), scale.meta, p.text_tertiary),
        add_row,
    ]
    .spacing(ui.gap(2));

    if let Some(word) = &spell.word_removed {
        let label = trf("„{word}“ entfernt", &[("word", word)]);
        section = section.push(
            container(
                row![
                    ui.text(label, scale.meta, p.toast_text),
                    Space::new().width(Length::Fill),
                    button(ui.text(tr(UNDO), scale.meta, p.toast_link))
                        .padding([0.0, ui.gap(1)])
                        .on_press(msg(SpellMsg::WordRestore))
                        .style(style::flat_button(p, t.radius.small)),
                ]
                .align_y(Alignment::Center),
            )
            .padding([ui.gap(1), ui.gap(3)])
            .style(style::card(
                p.toast_background,
                p.toast_background,
                t.radius.medium,
            )),
        );
    }

    if spell.words.is_empty() {
        section = section.push(ui.text(tr(EMPTY), scale.meta, p.text_secondary));
        return section.into();
    }
    let mut list = column![].spacing(ui.gap(0));
    for word in &spell.words {
        list = list.push(
            row![
                ui.text(word.as_str(), scale.list, p.text)
                    .width(Length::Fill),
                button(ui.text(tr(REMOVE), scale.meta, p.danger))
                    .padding([ui.gap(0), ui.gap(2)])
                    .on_press(msg(SpellMsg::WordRemove(word.clone())))
                    .style(style::flat_button(p, t.radius.small)),
            ]
            .align_y(Alignment::Center),
        );
    }
    section
        .push(
            container(list)
                .padding([ui.gap(1), ui.gap(3)])
                .style(style::card(p.background, p.border, t.radius.medium)),
        )
        .into()
}
