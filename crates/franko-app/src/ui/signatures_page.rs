//! Einstellungsseite „Signaturen“ (M11).

use franko_core::i18n::{tr, trf};
use franko_core::signature::Signatures;
use iced::widget::{Space, button, column, container, row, text_editor, text_input};
use iced::{Alignment, Background, Border, Element, Length};

use super::{Ui, controls, style};
use crate::app::Message;
use crate::app::signatures::{SignatureEditor, SignatureMsg};
use crate::icons::Icon;

pub const TITLE: &str = "Signaturen";
pub const ADD: &str = "Signatur hinzufügen";
pub const SEPARATOR: &str = "Trennzeile „-- “ vor die Signatur setzen";
pub const EMPTY: &str =
    "Noch keine Signaturen. Welche eine Identität nutzt, legst du beim Konto fest.";
pub const NAME: &str = "Name";
pub const PLAIN: &str = "Nur Text";
pub const FORMATTED: &str = "Formatiert";
pub const REMOVE: &str = "Entfernen";
pub const DONE: &str = "Fertig";
pub const UNDO: &str = "Rückgängig";

pub mod ids {
    pub const NAME: &str = "signatur-name";
    pub const BODY: &str = "signatur-text";
}

fn msg(m: SignatureMsg) -> Message {
    Message::Signatures(m)
}

pub fn view<'a>(
    ui: Ui<'a>,
    signatures: &'a Signatures,
    editor: &'a SignatureEditor,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;

    let mut page = column![
        row![
            ui.text(tr(TITLE), scale.preview_subject, p.text),
            Space::new().width(Length::Fill),
            button(
                row![
                    ui.icon(Icon::Plus, t.size.icon_regular, p.text_secondary),
                    ui.text(tr(ADD), scale.list, p.text)
                ]
                .spacing(ui.gap(1))
                .align_y(Alignment::Center),
            )
            .padding([ui.gap(1) + 2.0, ui.gap(2)])
            .on_press(msg(SignatureMsg::Add))
            .style(style::secondary_button(p, t.radius.medium)),
        ]
        .align_y(Alignment::Center),
        controls::check(
            ui,
            tr(SEPARATOR),
            signatures.separator,
            msg(SignatureMsg::Separator(!signatures.separator)),
        ),
    ]
    .spacing(ui.gap(3));

    if let Some((_, removed)) = &editor.removed {
        page = page.push(
            container(
                row![
                    ui.text(
                        trf("„{name}“ entfernt", &[("name", &removed.name)]),
                        scale.meta,
                        p.toast_text
                    ),
                    Space::new().width(Length::Fill),
                    button(ui.text(tr(UNDO), scale.meta, p.toast_link))
                        .padding([0.0, ui.gap(1)])
                        .on_press(msg(SignatureMsg::Restore))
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

    if signatures.list.is_empty() {
        page = page.push(ui.text(tr(EMPTY), scale.meta, p.text_tertiary));
    }
    for s in &signatures.list {
        if editor.editing.as_deref() == Some(s.id.as_str()) {
            let mode = row![
                controls::option(
                    ui,
                    tr(PLAIN),
                    !s.formatted,
                    msg(SignatureMsg::Formatted(false))
                ),
                controls::option(
                    ui,
                    tr(FORMATTED),
                    s.formatted,
                    msg(SignatureMsg::Formatted(true))
                ),
            ]
            .spacing(ui.gap(3));
            let body = text_editor(&editor.content)
                .id(ids::BODY)
                .on_action(|a| msg(SignatureMsg::Body(a)))
                .height(140)
                .size(scale.mail_body.size)
                .padding(ui.gap(2))
                .style(move |_, _| text_editor::Style {
                    background: Background::Color(p.background),
                    border: Border {
                        color: p.border,
                        width: 1.0,
                        radius: t.radius.medium.into(),
                    },
                    placeholder: p.text_tertiary,
                    value: p.text,
                    selection: p.selection,
                });
            let card = column![
                column![
                    ui.text(tr(NAME), scale.meta, p.text_secondary),
                    text_input(tr(NAME), &s.name)
                        .id(ids::NAME)
                        .on_input(|v| msg(SignatureMsg::Name(v)))
                        .padding([ui.gap(1) + 2.0, ui.gap(2)])
                        .size(scale.mail_body.size)
                        .style(style::input(p, t.radius.medium)),
                ]
                .spacing(ui.gap(0)),
                mode,
                body,
                row![
                    button(ui.text(tr(REMOVE), scale.list, p.danger))
                        .padding([ui.gap(1) + 2.0, ui.gap(3)])
                        .on_press(msg(SignatureMsg::Remove(s.id.clone())))
                        .style(style::secondary_button(p, t.radius.medium)),
                    Space::new().width(Length::Fill),
                    button(ui.text(tr(DONE), scale.section, p.on_accent))
                        .padding([ui.gap(1) + 2.0, ui.gap(4)])
                        .on_press(msg(SignatureMsg::Edit(None)))
                        .style(style::primary_button(p, t.radius.medium)),
                ],
            ]
            .spacing(ui.gap(2));
            page = page.push(container(card).padding(ui.gap(3)).style(style::card(
                p.background,
                p.border,
                t.radius.medium,
            )));
        } else {
            let preview = s.text.lines().next().unwrap_or("").to_owned();
            page = page.push(
                button(
                    column![
                        ui.text(s.name.as_str(), scale.list_unread, p.text),
                        super::main_window::clipped(
                            ui.text(preview, scale.meta, p.text_secondary)
                                .wrapping(iced::widget::text::Wrapping::None)
                        ),
                    ]
                    .spacing(2),
                )
                .width(Length::Fill)
                .padding([ui.gap(1), ui.gap(2)])
                .on_press(msg(SignatureMsg::Edit(Some(s.id.clone()))))
                .style(style::flat_button(p, t.radius.medium)),
            );
        }
    }
    page.into()
}
