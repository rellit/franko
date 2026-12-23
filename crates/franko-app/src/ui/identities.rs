//! Abschnitt „Identitäten“ auf der Kontoseite der Einstellungen (M11).

use franko_core::account::{AccountId, Identity};
use franko_core::i18n::{tr, trf};
use franko_core::settings::Settings;
use iced::widget::{Space, button, column, container, pick_list, row, text_input};
use iced::{Alignment, Element, Length};

use super::{Ui, controls, style};
use crate::app::Message;
use crate::app::identities::{IdentityMsg, PgpOption};
use crate::icons::Icon;

pub const ADD: &str = "Identität hinzufügen";
pub const REMOVE: &str = "Entfernen";
pub const UNDO: &str = "Rückgängig";
pub const NONE: &str = "Keine";
pub const AUTOCRYPT: &str = "Meinen Schlüssel mitschicken (Autocrypt)";
pub const PREFER_ENCRYPT: &str = "Verschlüsselung bevorzugen";
pub const ENCRYPT_WHEN_POSSIBLE: &str = "Verschlüsseln, wenn möglich";
pub const ATTACH_KEY: &str = "Öffentlichen Schlüssel anhängen";
pub const SYSTEM_LANGUAGE: &str = "Wie das System";
pub const NO_DICTIONARY: &str = "Kein Wörterbuch installiert – die Rechtschreibprüfung bleibt aus. Was zu installieren ist, steht unter Einstellungen → Schreiben.";

/// Eintrag einer Auswahl: Wert und Anzeigetext.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub value: Option<String>,
    pub label: String,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

fn msg(m: IdentityMsg) -> Message {
    Message::Identity(m)
}

/// Auswahl mit „Keine“/„Wie das System“ vorn.
fn choices(first: &'static str, rest: impl Iterator<Item = (String, String)>) -> Vec<Choice> {
    let mut out = vec![Choice {
        value: None,
        label: tr(first).to_owned(),
    }];
    out.extend(rest.map(|(value, label)| Choice {
        value: Some(value),
        label,
    }));
    out
}

fn selected(list: &[Choice], value: Option<&String>) -> Option<Choice> {
    list.iter()
        .find(|c| c.value.as_ref() == value)
        .or_else(|| list.first())
        .cloned()
}

pub fn view<'a>(
    ui: Ui<'a>,
    settings: &'a Settings,
    index: usize,
    languages: &'a [String],
    removed: Option<&'a (AccountId, usize, Identity)>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let Some(account) = settings.accounts.get(index) else {
        return Space::new().into();
    };
    let id = account.id.clone();

    let signatures = choices(
        NONE,
        settings
            .signatures
            .list
            .iter()
            .map(|s| (s.id.clone(), s.name.clone())),
    );
    let langs = choices(
        SYSTEM_LANGUAGE,
        languages.iter().map(|l| (l.clone(), l.clone())),
    );

    let labelled =
        move |label: &'static str, field: Element<'a, Message>| -> Element<'a, Message> {
            column![ui.text(tr(label), scale.meta, p.text_secondary), field]
                .spacing(ui.gap(0))
                .width(Length::Fill)
                .into()
        };
    let input = move |placeholder: &'static str,
                      value: &'a str,
                      on: Box<dyn Fn(String) -> Message + 'a>|
          -> Element<'a, Message> {
        text_input(tr(placeholder), value)
            .on_input(on)
            .padding([ui.gap(1) + 2.0, ui.gap(2)])
            .size(scale.mail_body.size)
            .style(style::input(p, t.radius.medium))
            .into()
    };
    let select = move |list: Vec<Choice>,
                       value: Option<&String>,
                       on: Box<dyn Fn(Option<String>) -> Message + 'a>|
          -> Element<'a, Message> {
        let current = selected(&list, value);
        pick_list(list, current, move |c: Choice| on(c.value))
            .text_size(scale.mail_body.size)
            .padding([ui.gap(1) + 2.0, ui.gap(2)])
            .width(Length::Fill)
            .style(style::select(p, t.radius.medium))
            .menu_style(style::menu(p, t.radius.small))
            .into()
    };

    let mut section = column![
        row![
            ui.text(tr("IDENTITÄTEN"), scale.label, p.text_tertiary),
            Space::new().width(Length::Fill),
            button(
                row![
                    ui.icon(Icon::Plus, t.size.icon_small, p.text_secondary),
                    ui.text(tr(ADD), scale.meta, p.text)
                ]
                .spacing(ui.gap(1))
                .align_y(Alignment::Center),
            )
            .padding([ui.gap(1), ui.gap(2)])
            .on_press(msg(IdentityMsg::Add(id.clone())))
            .style(style::secondary_button(p, t.radius.medium)),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(ui.gap(2));

    if let Some((account_id, _, identity)) = removed
        && account_id == &id
    {
        section = section.push(
            container(
                row![
                    ui.text(
                        trf("„{address}“ entfernt", &[("address", &identity.address)]),
                        scale.meta,
                        p.toast_text
                    ),
                    Space::new().width(Length::Fill),
                    button(ui.text(tr(UNDO), scale.meta, p.toast_link))
                        .padding([0.0, ui.gap(1)])
                        .on_press(msg(IdentityMsg::Restore))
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

    let several = account.identities.len() > 1;
    for (n, identity) in account.identities.iter().enumerate() {
        let (a1, a2, a3, a4, a5, a6) = (
            id.clone(),
            id.clone(),
            id.clone(),
            id.clone(),
            id.clone(),
            id.clone(),
        );
        let first = row![
            labelled(
                "Name",
                input(
                    "Name",
                    &identity.name,
                    Box::new(move |v| msg(IdentityMsg::Name(a1.clone(), n, v)))
                )
            ),
            labelled(
                "Adresse",
                input(
                    "name@example.org",
                    &identity.address,
                    Box::new(move |v| msg(IdentityMsg::Address(a2.clone(), n, v)))
                )
            ),
        ]
        .spacing(ui.gap(2));
        let language: Element<'a, Message> = if languages.is_empty() {
            ui.text(tr("Kein Wörterbuch"), scale.meta, p.text_tertiary)
                .into()
        } else {
            select(
                langs.clone(),
                identity.spell_language.as_ref(),
                Box::new(move |v| msg(IdentityMsg::Language(a4.clone(), n, v))),
            )
        };
        let second = row![
            labelled(
                "Antwort an",
                input(
                    "Optional",
                    identity.reply_to.as_deref().unwrap_or(""),
                    Box::new(move |v| msg(IdentityMsg::ReplyTo(a3.clone(), n, v)))
                )
            ),
            labelled("Rechtschreibung", language),
        ]
        .spacing(ui.gap(2));
        let third = row![
            labelled(
                "Signatur für neue Mails",
                select(
                    signatures.clone(),
                    identity.signature_new.as_ref(),
                    Box::new(move |v| msg(IdentityMsg::SignatureNew(a5.clone(), n, v))),
                )
            ),
            labelled(
                "Signatur für Antworten und Weiterleitungen",
                select(
                    signatures.clone(),
                    identity.signature_reply.as_ref(),
                    Box::new(move |v| msg(IdentityMsg::SignatureReply(a6.clone(), n, v))),
                )
            ),
        ]
        .spacing(ui.gap(2));
        // Signieren und Verschlüsseln (M12).
        let method = identity.crypto;
        let (a7, a8) = (id.clone(), id.clone());
        let crypto_row = row![
            ui.text(tr("Verschlüsselung"), scale.meta, p.text_secondary),
            controls::option(
                ui,
                "OpenPGP",
                method == franko_core::account::CryptoMethod::OpenPgp,
                msg(IdentityMsg::Crypto(
                    a7.clone(),
                    n,
                    franko_core::account::CryptoMethod::OpenPgp
                ))
            ),
            controls::option(
                ui,
                "S/MIME",
                method == franko_core::account::CryptoMethod::Smime,
                msg(IdentityMsg::Crypto(
                    a7,
                    n,
                    franko_core::account::CryptoMethod::Smime
                ))
            ),
            Space::new().width(Length::Fill),
            controls::check(
                ui,
                tr("Neue Mails standardmäßig signieren"),
                identity.sign,
                msg(IdentityMsg::Sign(a8, n, !identity.sign))
            ),
        ]
        .spacing(ui.gap(3))
        .align_y(Alignment::Center);
        // Eigener OpenPGP-Schlüssel (ADR 0023).
        let pgp = |label: &'a str, option: PgpOption, on: bool| {
            controls::check(
                ui,
                label,
                on,
                msg(IdentityMsg::OpenPgp(id.clone(), n, option, !on)),
            )
        };
        let pgp_rows = column![
            row![
                pgp(tr(AUTOCRYPT), PgpOption::Autocrypt, identity.autocrypt),
                pgp(
                    tr(PREFER_ENCRYPT),
                    PgpOption::PreferEncrypt,
                    identity.prefer_encrypt
                ),
            ]
            .spacing(ui.gap(3))
            .align_y(Alignment::Center),
            row![
                pgp(
                    tr(ENCRYPT_WHEN_POSSIBLE),
                    PgpOption::EncryptWhenPossible,
                    identity.encrypt_when_possible
                ),
                pgp(tr(ATTACH_KEY), PgpOption::AttachKey, identity.attach_key),
            ]
            .spacing(ui.gap(3))
            .align_y(Alignment::Center),
        ]
        .spacing(ui.gap(1));
        let below = identity.reply_below;
        let mut fourth = row![
            controls::option(
                ui,
                tr("Antwort über dem Zitat"),
                !below,
                msg(IdentityMsg::ReplyBelow(id.clone(), n, false))
            ),
            controls::option(
                ui,
                tr("Antwort unter dem Zitat"),
                below,
                msg(IdentityMsg::ReplyBelow(id.clone(), n, true))
            ),
            Space::new().width(Length::Fill),
        ]
        .spacing(ui.gap(3))
        .align_y(Alignment::Center);
        if several {
            fourth = fourth.push(
                button(ui.text(tr(REMOVE), scale.meta, p.danger))
                    .padding([ui.gap(1), ui.gap(2)])
                    .on_press(msg(IdentityMsg::Remove(id.clone(), n)))
                    .style(style::secondary_button(p, t.radius.medium)),
            );
        }
        section = section.push(
            container(
                column![first, second, third, crypto_row, pgp_rows, fourth].spacing(ui.gap(2)),
            )
            .padding(ui.gap(3))
            .style(style::card(p.background, p.border, t.radius.medium)),
        );
    }
    if languages.is_empty() {
        section = section.push(ui.text(tr(NO_DICTIONARY), scale.meta, p.text_tertiary));
    }
    section.into()
}
