//! Abschnitte „Rechtschreibprüfung“ und „Benutzerwörterbuch“ auf der Einstellungsseite
//! „Schreiben“ (M11): gefundene Wörterbücher bzw. wie man sie installiert (mit „Erneut suchen“),
//! dazu Wörter, die die Prüfung nie markiert – ansehen, hinzufügen, entfernen mit Rückgängig.

use franko_core::i18n::{tr, trf};
use iced::widget::{Space, button, column, container, row, text_input};
use iced::{Alignment, Element, Font, Length};

use super::{Ui, style};
use crate::app::Message;
use crate::app::spell::{Spell, SpellMsg};

pub const CHECK_TITLE: &str = "RECHTSCHREIBPRÜFUNG";
pub const FOUND: &str = "Wörterbücher: {languages}";
pub const SEARCHING: &str = "Wörterbücher werden gesucht …";
pub const MISSING: &str = "Kein Wörterbuch installiert – die Rechtschreibprüfung bleibt aus.";
pub const INSTALL: &str =
    "Unter {system} installierst du die Prüfung für Deutsch und Englisch im Terminal mit:";
pub const SEE_HELP: &str =
    "Welche Pakete dein System braucht, steht in der Hilfe „Rechtschreibprüfung“.";
pub const AFTER: &str = "Danach „Erneut suchen“ – ein Neustart ist nicht nötig.";
pub const COPY: &str = "Befehl kopieren";
pub const COPIED: &str = "Kopiert";
pub const RESCAN: &str = "Erneut suchen";
/// Link im Verfassen-Fenster neben „Kein Wörterbuch installiert“.
pub const SET_UP: &str = "Einrichten";

/// Satz vor dem Installationsbefehl.
pub fn install_text(system: &str) -> String {
    trf(INSTALL, &[("system", &system)])
}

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

/// Abschnitt „Rechtschreibprüfung“: gefundene Wörterbücher, sonst wie man sie installiert.
pub fn check_view<'a>(ui: Ui<'a>, spell: &'a Spell) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let mut section =
        column![ui.text(tr(CHECK_TITLE), scale.label, p.text_tertiary)].spacing(ui.gap(2));
    let rescan = button(ui.text(
        tr(if spell.searching { SEARCHING } else { RESCAN }),
        scale.list,
        p.text,
    ))
    .padding([ui.gap(1) + 2.0, ui.gap(3)])
    .on_press_maybe((!spell.searching).then(|| msg(SpellMsg::Rescan)))
    .style(style::secondary_button(p, t.radius.medium));

    if !spell.ready {
        return section
            .push(ui.text(tr(SEARCHING), scale.meta, p.text_secondary))
            .into();
    }
    if !spell.languages.is_empty() {
        let found = trf(FOUND, &[("languages", &spell.languages.join(", "))]);
        return section
            .push(
                row![
                    ui.text(found, scale.list, p.text).width(Length::Fill),
                    rescan
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            )
            .into();
    }
    section = section.push(ui.text(tr(MISSING), scale.list, p.text));
    match &spell.setup {
        Some(setup) => {
            section =
                section.push(ui.text(install_text(&setup.system), scale.meta, p.text_secondary));
            section = section.push(
                container(
                    ui.text(setup.command.as_str(), scale.list, p.text)
                        .font(Font::MONOSPACE),
                )
                .padding([ui.gap(2), ui.gap(3)])
                .width(Length::Fill)
                .style(style::card(p.sidebar, p.border, t.radius.medium)),
            );
            let copy = button(ui.text(
                tr(if spell.copied { COPIED } else { COPY }),
                scale.list,
                p.on_accent,
            ))
            .padding([ui.gap(1) + 2.0, ui.gap(3)])
            .on_press(msg(SpellMsg::CopyCommand))
            .style(style::primary_button(p, t.radius.medium));
            section = section.push(row![copy, rescan].spacing(ui.gap(2)));
            section = section.push(ui.text(tr(AFTER), scale.meta, p.text_tertiary));
        }
        None => {
            section = section.push(ui.text(tr(SEE_HELP), scale.meta, p.text_secondary));
            section = section.push(rescan);
        }
    }
    section.into()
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
