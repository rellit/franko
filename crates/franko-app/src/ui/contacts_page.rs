//! Seite „Kontakte“ in den Einstellungen (ADR 0015): Liste mit Suche, Bearbeiten an Ort und
//! Stelle, Import/Export als vCard, Adressbücher des Systems.

use franko_core::i18n::{number, tr, trf};
use iced::widget::{Space, button, column, container, row, text_input};
use iced::{Alignment, Element, Length};

use super::{Ui, style};
use crate::app::Message;
use crate::app::contacts::{ADD, Contacts, ContactsMsg, EXPORT, IMPORT, SYSTEM};
use crate::icons::Icon;

pub const TITLE: &str = "Kontakte";
pub const SEARCH: &str = "Kontakte durchsuchen";
pub const EMPTY: &str =
    "Noch keine Kontakte. Im Mailkopf übernimmt „…“ → „Zu Kontakten hinzufügen“ den Absender.";
pub const NO_MATCH: &str = "Kein Kontakt passt zur Suche.";
pub const NO_NAME: &str = "(ohne Namen)";
pub const NAME: &str = "Name";
pub const ADDRESSES: &str = "Adressen";
pub const NOTE: &str = "Notiz";
pub const REMOVE: &str = "Entfernen";
pub const DONE: &str = "Fertig";
pub const UNDO: &str = "Rückgängig";
/// Höchstens so viele Zeilen; den Rest findet die Suche.
pub const MAX_ROWS: usize = 200;

/// Ids der Felder (Tests, Fokus).
pub mod ids {
    pub const SEARCH: &str = "kontakte-suche";
    pub const NAME: &str = "kontakt-name";
    pub const ADDRESSES: &str = "kontakt-adressen";
    pub const NOTE: &str = "kontakt-notiz";
}

fn msg(m: ContactsMsg) -> Message {
    Message::Contacts(m)
}

/// Was unter „Adressbücher des Systems“ steht.
pub fn system_status(contacts: &Contacts, on: bool) -> Option<String> {
    if !on {
        return None;
    }
    if cfg!(target_os = "windows") {
        return Some(tr("Unter Windows nicht möglich: Windows gibt sein Adressbuch nur an Apps aus dem Store heraus.").to_owned());
    }
    if cfg!(target_os = "macos") {
        return Some(tr("Unter macOS folgt das mit dem signierten App-Paket.").to_owned());
    }
    Some(match &contacts.system {
        None => tr("Wird gelesen …").to_owned(),
        Some(s) if s.sources.is_empty() => {
            tr("Kein Adressbuch gefunden (GNOME oder KDE).").to_owned()
        }
        Some(s) => {
            let addresses: usize = s.contacts.iter().map(|c| c.emails.len()).sum();
            trf(
                "Gefunden: {sources} · {count} Adressen",
                &[
                    ("sources", &s.sources.join(", ")),
                    ("count", &number(addresses as u64)),
                ],
            )
        }
    })
}

pub fn view<'a>(ui: Ui<'a>, contacts: &'a Contacts, system_on: bool) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;

    let action = move |icon: Icon, label: &'static str, m: ContactsMsg| {
        button(
            row![
                ui.icon(icon, t.size.icon_regular, p.text_secondary),
                ui.text(tr(label), scale.list, p.text)
            ]
            .spacing(ui.gap(1))
            .align_y(Alignment::Center),
        )
        .padding([ui.gap(1) + 2.0, ui.gap(2)])
        .on_press(msg(m))
        .style(style::secondary_button(p, t.radius.medium))
    };
    let input = move |placeholder: &'static str, value: &'a str| {
        text_input(tr(placeholder), value)
            .padding([ui.gap(1) + 2.0, ui.gap(2)])
            .size(scale.mail_body.size)
            .style(style::input(p, t.radius.medium))
    };

    let toolbar = row![
        input(SEARCH, &contacts.query)
            .id(ids::SEARCH)
            .on_input(|q| msg(ContactsMsg::Query(q)))
            .width(Length::Fill),
        action(Icon::UserPlus, ADD, ContactsMsg::Add),
        action(Icon::Upload, IMPORT, ContactsMsg::Import),
        action(Icon::Download, EXPORT, ContactsMsg::Export),
    ]
    .spacing(ui.gap(2))
    .align_y(Alignment::Center);

    let mut page = column![
        ui.text(tr(TITLE), scale.preview_subject, p.text),
        ui.text(
            tr("Name, Adressen und eine Notiz – Franko schlägt sie beim Schreiben zuerst vor."),
            scale.meta,
            p.text_tertiary
        ),
        toolbar,
    ]
    .spacing(ui.gap(3));

    if let Some(notice) = &contacts.notice {
        page = page.push(ui.text(notice.as_str(), scale.meta, p.text_secondary));
    }
    if let Some(removed) = &contacts.removed {
        let label = trf("„{name}“ entfernt", &[("name", &removed.label())]);
        page = page.push(
            container(
                row![
                    ui.text(label, scale.meta, p.toast_text),
                    Space::new().width(Length::Fill),
                    button(ui.text(tr(UNDO), scale.meta, p.toast_link))
                        .padding([0.0, ui.gap(1)])
                        .on_press(msg(ContactsMsg::Restore))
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

    let shown = contacts.filtered();
    let mut list = column![].spacing(ui.gap(1));
    for contact in shown.iter().take(MAX_ROWS) {
        if contacts.editing.as_deref() == Some(contact.uid.as_str()) {
            let labelled =
                move |label: &'static str, field: iced::widget::TextInput<'a, Message>| {
                    column![ui.text(tr(label), scale.meta, p.text_secondary), field]
                        .spacing(ui.gap(0))
                        .width(Length::Fill)
                };
            let editor = column![
                labelled(
                    NAME,
                    input(NAME, &contact.name)
                        .id(ids::NAME)
                        .on_input(|v| msg(ContactsMsg::Name(v)))
                ),
                labelled(
                    ADDRESSES,
                    input("anna@example.org, …", &contacts.emails_input)
                        .id(ids::ADDRESSES)
                        .on_input(|v| msg(ContactsMsg::Emails(v)))
                ),
                labelled(
                    NOTE,
                    input(NOTE, &contact.note)
                        .id(ids::NOTE)
                        .on_input(|v| msg(ContactsMsg::Note(v)))
                ),
                row![
                    button(ui.text(tr(REMOVE), scale.list, p.danger))
                        .padding([ui.gap(1) + 2.0, ui.gap(3)])
                        .on_press(msg(ContactsMsg::Remove(contact.uid.clone())))
                        .style(style::secondary_button(p, t.radius.medium)),
                    Space::new().width(Length::Fill),
                    button(ui.text(tr(DONE), scale.section, p.on_accent))
                        .padding([ui.gap(1) + 2.0, ui.gap(4)])
                        .on_press(msg(ContactsMsg::Edit(None)))
                        .style(style::primary_button(p, t.radius.medium)),
                ]
                .spacing(ui.gap(2)),
            ]
            .spacing(ui.gap(2));
            list = list.push(container(editor).padding(ui.gap(3)).style(style::card(
                p.background,
                p.border,
                t.radius.medium,
            )));
        } else {
            let name = if contact.name.trim().is_empty() {
                tr(NO_NAME)
            } else {
                contact.name.as_str()
            };
            let mut lines = column![
                super::main_window::clipped(
                    ui.text(name, scale.list_unread, p.text)
                        .wrapping(iced::widget::text::Wrapping::None)
                ),
                super::main_window::clipped(
                    ui.text(contact.emails.join(", "), scale.meta, p.text_secondary)
                        .wrapping(iced::widget::text::Wrapping::None)
                ),
            ]
            .spacing(2);
            if !contact.note.is_empty() {
                lines = lines.push(super::main_window::clipped(
                    ui.text(contact.note.as_str(), scale.meta, p.text_tertiary)
                        .wrapping(iced::widget::text::Wrapping::None),
                ));
            }
            list = list.push(
                button(lines)
                    .width(Length::Fill)
                    .padding([ui.gap(1), ui.gap(2)])
                    .on_press(msg(ContactsMsg::Edit(Some(contact.uid.clone()))))
                    .style(style::flat_button(p, t.radius.medium)),
            );
        }
    }
    if contacts.book.contacts.is_empty() {
        list = list.push(ui.text(tr(EMPTY), scale.meta, p.text_tertiary));
    } else if shown.is_empty() {
        list = list.push(ui.text(tr(NO_MATCH), scale.meta, p.text_tertiary));
    } else if shown.len() > MAX_ROWS {
        list = list.push(ui.text(
            trf(
                "{count} weitere – die Suche findet sie.",
                &[("count", &number((shown.len() - MAX_ROWS) as u64))],
            ),
            scale.meta,
            p.text_tertiary,
        ));
    }
    page = page.push(list);

    // Adressbücher des Systems.
    let mark: Element<'a, Message> = if system_on {
        ui.icon(Icon::Check, 12.0, p.on_accent).into()
    } else {
        Space::new().into()
    };
    let boxed = container(mark).center(16).style(style::card(
        if system_on { p.accent } else { p.background },
        if system_on { p.accent } else { p.border },
        4.0,
    ));
    let mut system = column![
        ui.text(tr("ADRESSBÜCHER DES SYSTEMS"), scale.label, p.text_tertiary),
        button(
            row![boxed, ui.text(tr(SYSTEM), scale.mail_body, p.text)]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
        )
        .padding([ui.gap(0), ui.gap(1)])
        .on_press(msg(ContactsMsg::System(!system_on)))
        .style(style::flat_button(p, t.radius.small)),
    ]
    .spacing(ui.gap(2));
    if let Some(status) = system_status(contacts, system_on) {
        system = system.push(ui.text(status, scale.meta, p.text_tertiary));
    }
    page.push(system).into()
}
