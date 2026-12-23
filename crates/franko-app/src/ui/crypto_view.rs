//! Signatur und Verschlüsselung in der Leseansicht (M12): Siegel und Schloss im Mailkopf,
//! Details unter dem Siegel, Warnung bei ungültiger Signatur, Entsperren gesperrter Schlüssel.

use franko_core::i18n::{current, tr, trf};
use franko_crypto::{KeyInfo, Method, Seal, SignatureReport, Verdict};
use iced::widget::{Space, button, column, container, row, text_input};
use iced::{Alignment, Background, Color, Element, Length, Theme};

use super::{Ui, style};
use crate::app::own_keys::{KeyMailMsg, key_mail_text, setup_code_hint};
use crate::app::{Message, Pane, ReaderMsg};
use crate::crypto::{Crypt, KeyMail, key_label, method_name};
use crate::dates;
use crate::icons::Icon;
use crate::reader::{Loaded, Reader};

pub const SEAL_VALID: &str = "Signatur gültig";
pub const SEAL_UNKNOWN: &str = "Gültig, Schlüssel unbekannt oder neu";
pub const SEAL_NO_KEY: &str = "Nicht prüfbar – Schlüssel fehlt";
pub const LOOKUP_SIGNER: &str = "Schlüssel suchen";
pub const LOOKUP_SIGNER_BUSY: &str = "Suche läuft …";
pub const SEAL_UNSUPPORTED: &str = "Nicht prüfbar";
pub const SEAL_INVALID: &str = "Ungültig oder verändert";
pub const ENCRYPTED: &str = "Verschlüsselt";
pub const INVALID_WARNING: &str = "Die Signatur ist ungültig: Die Mail wurde nach dem Signieren \
     verändert oder die Signatur ist beschädigt. Sei vorsichtig mit dem Inhalt.";
pub const UNLOCK_BUTTON: &str = "Entsperren";
pub const REMEMBER: &str = "Passphrase im Schlüsselbund merken";
pub const MARK_VERIFIED: &str = "Als überprüft markieren";
pub const UNMARK_VERIFIED: &str = "Überprüfung zurücknehmen";
pub const TRUST_CERT: &str = "Zertifikat vertrauen";
pub const UNTRUST_CERT: &str = "Nicht mehr vertrauen";
pub const ACCEPT_KEY: &str = "Neuen Schlüssel annehmen";
pub const OFFER: &str = "{name} hat einen OpenPGP-Schlüssel mitgeschickt.";
pub const OFFER_CHANGED: &str =
    "{name} hat einen anderen OpenPGP-Schlüssel mitgeschickt als den bisher bekannten.";
pub const OFFER_ACCEPT: &str = "Schlüssel übernehmen";
pub const OFFER_REJECT: &str = "Nicht übernehmen";
pub const OFFER_REJECTED: &str = "Schlüssel nicht übernommen.";
pub const UNDO: &str = "Rückgängig";
pub const LOCKED_SNIPPET: &str = "Verschlüsselte Mail";
pub const CONFIRM_ADDRESS: &str = "Adresse bestätigen";
pub const CONFIRM_PUBLICATION: &str = "Veröffentlichung bestätigen";
pub const SETUP_KEY: &str = "Schlüssel einrichten";

/// Id des Passphrase-Felds (Tests).
pub fn passphrase_id(pane: Pane) -> String {
    match pane {
        Pane::Preview => "vorschau-passphrase".to_owned(),
        Pane::Window(id) => format!("fenster-passphrase-{id:?}"),
    }
}

/// Text des Siegels zu einer Signatur.
pub fn seal_label(report: &SignatureReport) -> &'static str {
    match report.verdict {
        Verdict::Valid => SEAL_VALID,
        Verdict::ValidUnknown => SEAL_UNKNOWN,
        Verdict::NoPublicKey => SEAL_NO_KEY,
        Verdict::Unsupported => SEAL_UNSUPPORTED,
        Verdict::Invalid => SEAL_INVALID,
    }
}

/// Die maßgebliche Signatur (die schlechteste).
fn worst(signatures: &[SignatureReport]) -> Option<&SignatureReport> {
    signatures.iter().max_by_key(|s| match s.verdict.seal() {
        Seal::Green => 0,
        Seal::Yellow => 1,
        Seal::Red => 2,
    })
}

fn seal_colors(ui: Ui<'_>, seal: Seal) -> (Color, Color, Icon) {
    let p = ui.p;
    match seal {
        Seal::Green => (p.success_background, p.success, Icon::ShieldCheck),
        Seal::Yellow => (p.warning_background, p.warning_text, Icon::ShieldAlert),
        Seal::Red => (
            Color {
                a: 0.12,
                ..p.danger
            },
            p.danger,
            Icon::ShieldX,
        ),
    }
}

fn pill_style(background: Color, hover: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(Background::Color(match status {
            button::Status::Hovered | button::Status::Pressed => hover,
            _ => background,
        })),
        border: iced::Border {
            radius: 999.0.into(),
            ..iced::Border::default()
        },
        ..button::Style::default()
    }
}

/// Siegel und Schloss für den Mailkopf; ein Klick schickt `press` (Details aufklappen bzw. im
/// Verlauf: Mail im eigenen Fenster öffnen).
pub fn chips<'a>(ui: Ui<'a>, loaded: &'a Loaded, press: Message) -> Option<Element<'a, Message>> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let pill = move |icon: Icon, label: String, fg: Color, bg: Color| {
        button(
            row![
                ui.icon(icon, t.size.icon_small, fg),
                ui.text(label, scale.meta, fg)
            ]
            .spacing(ui.gap(1))
            .align_y(Alignment::Center),
        )
        .padding([ui.gap(0) + 2.0, ui.gap(2)])
        .on_press(press.clone())
        .style(pill_style(bg, Color { a: 0.8, ..bg }))
    };
    let mut items = row![].spacing(ui.gap(1)).align_y(Alignment::Center);
    let mut any = false;
    match &loaded.crypt {
        Crypt::None => return None,
        Crypt::Opened(status) => {
            if let Some(report) = worst(&status.signatures) {
                let (bg, fg, icon) = seal_colors(ui, report.verdict.seal());
                items = items.push(pill(
                    icon,
                    format!(
                        "{} · {}",
                        tr(seal_label(report)),
                        method_name(report.method)
                    ),
                    fg,
                    bg,
                ));
                any = true;
            }
            if let Some(key) = &status.encrypted {
                items = items.push(pill(
                    Icon::Lock,
                    format!("{} · {}", tr(ENCRYPTED), method_name(key.method)),
                    p.accent_text,
                    p.selection,
                ));
                any = true;
            }
        }
        Crypt::Locked(_) | Crypt::NoKey | Crypt::Unavailable => {
            items = items.push(pill(
                Icon::Lock,
                tr(ENCRYPTED).to_owned(),
                p.accent_text,
                p.selection,
            ));
            any = true;
        }
        Crypt::Failed(_) => {
            let (bg, fg, icon) = seal_colors(ui, Seal::Yellow);
            items = items.push(pill(icon, tr(SEAL_UNSUPPORTED).to_owned(), fg, bg));
            any = true;
        }
    }
    any.then(|| items.into())
}

/// Was unter dem Kopf steht: Details (aufgeklappt), Warnung bei ungültiger Signatur, Karte zum
/// Entsperren bzw. Hinweis, wenn der Inhalt verschlüsselt bleibt.
pub fn panel<'a>(
    ui: Ui<'a>,
    reader: &'a Reader,
    loaded: &'a Loaded,
    pane: Pane,
) -> Option<Element<'a, Message>> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let mut out = column![].spacing(ui.gap(3));
    let mut any = false;

    if let Crypt::Opened(status) = &loaded.crypt {
        if status
            .signatures
            .iter()
            .any(|s| s.verdict == Verdict::Invalid)
        {
            out = out.push(banner(ui, Icon::ShieldX, tr(INVALID_WARNING), p.danger));
            any = true;
        }
        if reader.seal.open {
            let sender = loaded.mail.from.first().and_then(|m| m.email.as_deref());
            out = out.push(details(ui, status, reader, sender, pane));
            any = true;
        }
    }
    if let Some(km) = &loaded.key_mail {
        out = out.push(key_mail_bar(ui, reader, km, pane));
        any = true;
    } else if let Some(note) = &reader.seal.key_note {
        out = out.push(banner(ui, Icon::KeyRound, note.clone(), p.success));
        any = true;
    }
    if let Some(offer) = &loaded.offer {
        out = out.push(offer_bar(ui, loaded, offer, pane));
        any = true;
    } else if let Some((email, fpr)) = &reader.seal.rejected {
        out = out.push(rejected_bar(ui, email, fpr, pane));
        any = true;
    }
    match &loaded.crypt {
        Crypt::Locked(keys) => {
            out = out.push(unlock(ui, reader, keys, pane));
            any = true;
        }
        Crypt::NoKey => {
            out = out.push(banner(
                ui,
                Icon::Lock,
                tr(
                    "Diese Mail ist verschlüsselt, aber an keinen deiner Schlüssel. Franko kann \
                    sie nicht lesen.",
                ),
                p.warning_text,
            ));
            any = true;
        }
        Crypt::Unavailable => {
            out = out.push(banner(
                ui,
                Icon::Lock,
                tr("Diese Mail ist verschlüsselt. Die Schlüsselablage ist nicht verfügbar."),
                p.warning_text,
            ));
            any = true;
        }
        Crypt::Failed(e) => {
            let text = if loaded.was_encrypted() {
                trf(
                    "Diese Mail kann Franko nicht entschlüsseln: {error}",
                    &[("error", e)],
                )
            } else {
                trf(
                    "Die Signatur lässt sich nicht prüfen: {error}",
                    &[("error", e)],
                )
            };
            out = out.push(banner(ui, Icon::ShieldAlert, text, p.warning_text));
            any = true;
        }
        Crypt::None | Crypt::Opened(_) => {}
    }
    let _ = scale;
    any.then(|| out.into())
}

/// „<Name> hat einen OpenPGP-Schlüssel mitgeschickt.“ mit Fingerabdruck und den Knöpfen
/// **Schlüssel übernehmen** und **Nicht übernehmen** (ADR 0023) – kein Dialog.
fn offer_bar<'a>(
    ui: Ui<'a>,
    loaded: &'a Loaded,
    offer: &'a franko_crypto::Offer,
    pane: Pane,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let from = loaded.mail.from.first();
    let name = from
        .and_then(|f| f.name.clone().filter(|n| !n.trim().is_empty()))
        .or_else(|| from.and_then(|f| f.email.clone()))
        .unwrap_or_else(|| offer.email.clone());
    let text = if loaded.offer_changes {
        trf(OFFER_CHANGED, &[("name", &name)])
    } else {
        trf(OFFER, &[("name", &name)])
    };
    let msg = move |m: ReaderMsg| Message::Reader(pane, m);
    let (email, fpr) = (offer.email.clone(), offer.fingerprint.clone());
    let color = p.accent_text;
    container(
        row![
            ui.icon(Icon::KeyRound, t.size.icon_regular, color),
            column![
                ui.text(text, scale.list, p.text),
                ui.text(
                    format!(
                        "{}: {}",
                        tr("Fingerabdruck"),
                        franko_crypto::grouped_fingerprint(&offer.fingerprint)
                    ),
                    scale.meta,
                    p.text_secondary
                ),
            ]
            .spacing(ui.gap(0))
            .width(Length::Fill),
            button(ui.text(tr(OFFER_ACCEPT), scale.list, p.on_accent))
                .padding([ui.gap(1), ui.gap(3)])
                .on_press(msg(ReaderMsg::AcceptOffer(email.clone(), fpr.clone())))
                .style(style::primary_button(p, t.radius.small)),
            button(ui.text(tr(OFFER_REJECT), scale.list, p.text))
                .padding([ui.gap(1), ui.gap(3)])
                .on_press(msg(ReaderMsg::RejectOffer(email, fpr)))
                .style(style::secondary_button(p, t.radius.small)),
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center),
    )
    .padding([ui.gap(2), ui.gap(3)])
    .width(Length::Fill)
    .style(style::card(
        Color { a: 0.10, ..color },
        Color { a: 0.35, ..color },
        t.radius.medium,
    ))
    .into()
}

/// Leiste zu eigenen Schlüsseln (M17 Teil C): **Adresse bestätigen**,
/// **Veröffentlichung bestätigen**, **Schlüssel einrichten**.
fn key_mail_bar<'a>(
    ui: Ui<'a>,
    reader: &'a Reader,
    km: &'a KeyMail,
    pane: Pane,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let msg = move |m: KeyMailMsg| Message::Reader(pane, ReaderMsg::KeyMail(m));
    let seal = &reader.seal;
    let color = p.accent_text;
    let primary = |label: &'static str, m: Option<KeyMailMsg>| {
        button(ui.text(tr(label), scale.list, p.on_accent))
            .padding([ui.gap(1), ui.gap(3)])
            .on_press_maybe(m.filter(|_| !seal.key_busy).map(msg))
            .style(style::primary_button(p, t.radius.small))
    };
    let mut first = row![
        ui.icon(Icon::KeyRound, t.size.icon_regular, color),
        ui.text(key_mail_text(km), scale.list, p.text)
            .width(Length::Fill),
    ]
    .spacing(ui.gap(2))
    .align_y(Alignment::Center);
    let mut col = column![].spacing(ui.gap(2));
    match km {
        KeyMail::Verify {
            target,
            key,
            email,
            link,
        } => {
            first = first.push(primary(
                CONFIRM_ADDRESS,
                Some(KeyMailMsg::ConfirmAddress(
                    *target,
                    key.clone(),
                    email.clone(),
                    link.clone(),
                )),
            ));
            col = col.push(first);
        }
        KeyMail::Wks { key, request } => {
            first = first.push(primary(
                CONFIRM_PUBLICATION,
                Some(KeyMailMsg::ConfirmWks(key.clone(), request.clone())),
            ));
            col = col.push(first);
        }
        KeyMail::Setup { known: true, .. } => col = col.push(first),
        KeyMail::Setup {
            payload,
            begin,
            needs_passphrase,
            ..
        } => {
            col = col.push(first);
            let placeholder = match begin {
                Some(b) => format!("{b}…"),
                None => setup_code_hint().to_owned(),
            };
            let ready = franko_crypto::wks::normalize_setup_code(&seal.setup_code).is_some()
                && (!needs_passphrase || !seal.setup_passphrase.is_empty());
            // Untereinander: passt auch in eine schmale Vorschau.
            let mut fields = column![
                text_input(&placeholder, seal.setup_code.as_str())
                    .id(setup_code_id(pane))
                    .on_input(move |v| msg(KeyMailMsg::SetupCode(v)))
                    .padding([ui.gap(1) + 2.0, ui.gap(2)])
                    .size(scale.mail_body.size)
                    .font(iced::Font::MONOSPACE)
                    .width(Length::Fill)
                    .style(style::input(p, t.radius.medium)),
            ]
            .spacing(ui.gap(2))
            .max_width(460.0);
            if *needs_passphrase {
                fields = fields.push(
                    text_input(
                        tr("Passphrase für den Schlüssel"),
                        seal.setup_passphrase.as_str(),
                    )
                    .secure(true)
                    .on_input(move |v| msg(KeyMailMsg::SetupPassphrase(v)))
                    .padding([ui.gap(1) + 2.0, ui.gap(2)])
                    .size(scale.mail_body.size)
                    .width(Length::Fill)
                    .style(style::input(p, t.radius.medium)),
                );
            }
            fields = fields.push(primary(
                SETUP_KEY,
                ready.then(|| KeyMailMsg::Setup(payload.clone())),
            ));
            col = col.push(fields);
        }
    }
    if seal.key_busy {
        col = col.push(ui.text(tr("Bitte warten …"), scale.meta, p.text_secondary));
    }
    if let Some(note) = &seal.key_note {
        col = col.push(ui.text(note.as_str(), scale.meta, p.success));
    }
    if let Some(e) = &seal.key_error {
        col = col.push(ui.text(e.as_str(), scale.meta, p.danger));
    }
    container(col)
        .padding([ui.gap(2), ui.gap(3)])
        .width(Length::Fill)
        .style(style::card(
            Color { a: 0.10, ..color },
            Color { a: 0.35, ..color },
            t.radius.medium,
        ))
        .into()
}

/// Id des Felds für den Setup-Code (Tests).
pub fn setup_code_id(pane: Pane) -> String {
    match pane {
        Pane::Preview => "vorschau-setup-code".to_owned(),
        Pane::Window(id) => format!("fenster-setup-code-{id:?}"),
    }
}

/// Nach **Nicht übernehmen**: Hinweis mit **Rückgängig**.
fn rejected_bar<'a>(ui: Ui<'a>, email: &'a str, fpr: &'a str, pane: Pane) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    container(
        row![
            ui.icon(Icon::KeyRound, t.size.icon_regular, p.text_secondary),
            ui.text(tr(OFFER_REJECTED), scale.list, p.text)
                .width(Length::Fill),
            button(ui.text(tr(UNDO), scale.list, p.text))
                .padding([ui.gap(1), ui.gap(3)])
                .on_press(Message::Reader(
                    pane,
                    ReaderMsg::RestoreOffer(email.to_owned(), fpr.to_owned())
                ))
                .style(style::secondary_button(p, t.radius.small)),
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center),
    )
    .padding([ui.gap(2), ui.gap(3)])
    .width(Length::Fill)
    .style(style::card(p.background, p.border, t.radius.medium))
    .into()
}

fn banner<'a>(
    ui: Ui<'a>,
    icon: Icon,
    message: impl Into<String>,
    color: Color,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    container(
        row![
            ui.icon(icon, t.size.icon_regular, color),
            ui.text(message.into(), t.typography.scale.list, p.text)
                .width(Length::Fill)
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center),
    )
    .padding([ui.gap(2), ui.gap(3)])
    .width(Length::Fill)
    .style(style::card(
        Color { a: 0.10, ..color },
        Color { a: 0.35, ..color },
        t.radius.medium,
    ))
    .into()
}

fn date(ts: i64) -> String {
    dates::day_month_year(current(), &dates::fixed(ts))
}

/// Sätze zu den Hinweisen einer Signatur.
pub fn notes(report: &SignatureReport) -> Vec<String> {
    let n = &report.notes;
    let mut out = Vec::new();
    match report.verdict {
        Verdict::Invalid => out.push(
            tr("Die Mail wurde nach dem Signieren verändert oder die Signatur ist beschädigt.")
                .to_owned(),
        ),
        Verdict::NoPublicKey => {
            out.push(tr("Der öffentliche Schlüssel des Absenders liegt nicht vor.").to_owned())
        }
        Verdict::Unsupported => {
            out.push(tr("Das Verfahren dieser Signatur unterstützt Franko nicht.").to_owned())
        }
        Verdict::Valid | Verdict::ValidUnknown => {}
    }
    if n.verified {
        out.push(match report.method {
            Method::OpenPgp => tr("Fingerabdruck von dir bestätigt.").to_owned(),
            Method::Smime => tr("Zertifikat von dir als vertrauenswürdig markiert.").to_owned(),
        });
    }
    if n.first_seen {
        out.push(
            tr(
                "Franko sieht diesen Schlüssel zum ersten Mal für diese Adresse. Vergleiche den \
                Fingerabdruck, wenn es wichtig ist.",
            )
            .to_owned(),
        );
    }
    if n.key_changed {
        out.push(tr("Für diese Adresse war bisher ein anderer Schlüssel bekannt.").to_owned());
    }
    if n.not_accepted {
        out.push(
            tr(
                "Schlüssel nicht übernommen: Er kam mit einer Mail und gilt erst, wenn du ihn \
                übernimmst.",
            )
            .to_owned(),
        );
    }
    if n.untrusted_chain {
        out.push(
            tr("Das Zertifikat stammt nicht von einer vertrauenswürdigen Zertifizierungsstelle.")
                .to_owned(),
        );
    }
    if n.expired {
        out.push(tr("Der Schlüssel bzw. das Zertifikat ist abgelaufen.").to_owned());
    }
    if n.expires_soon
        && let Some(exp) = report.signer.as_ref().and_then(|s| s.expires)
    {
        out.push(trf("Läuft bald ab: {date}", &[("date", &date(exp))]));
    }
    if n.not_yet_valid {
        out.push(tr("Das Zertifikat ist noch nicht gültig.").to_owned());
    }
    if n.revoked {
        out.push(tr("Der Schlüssel wurde widerrufen.").to_owned());
    }
    if n.sender_mismatch {
        out.push(tr("Die Absenderadresse gehört nicht zu diesem Schlüssel.").to_owned());
    }
    out
}

fn details<'a>(
    ui: Ui<'a>,
    status: &'a crate::crypto::Status,
    reader: &'a Reader,
    sender: Option<&'a str>,
    pane: Pane,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let msg = move |m: ReaderMsg| Message::Reader(pane, m);
    let line = move |label: &'static str, value: String| {
        row![
            ui.text(tr(label), scale.meta, p.text_secondary)
                .width(Length::Fixed(140.0)),
            ui.text(value, scale.meta, p.text).width(Length::Fill)
        ]
        .spacing(ui.gap(2))
    };
    let mut col = column![].spacing(ui.gap(2));
    for report in &status.signatures {
        let (_, fg, icon) = seal_colors(ui, report.verdict.seal());
        col = col.push(
            row![
                ui.icon(icon, t.size.icon_regular, fg),
                ui.text(
                    format!(
                        "{} · {}",
                        tr(seal_label(report)),
                        method_name(report.method)
                    ),
                    scale.list_unread,
                    fg
                )
            ]
            .spacing(ui.gap(1))
            .align_y(Alignment::Center),
        );
        let who = report
            .signer
            .as_ref()
            .and_then(|s| s.user_ids.first().cloned())
            .unwrap_or_else(|| tr("Unbekannt").to_owned());
        col = col.push(line("Unterzeichnet von", who));
        let fpr = report
            .signer
            .as_ref()
            .map(|s| s.key.to_string())
            .unwrap_or_else(|| franko_crypto::grouped_fingerprint(&report.signer_id));
        col = col.push(line(
            match report.method {
                Method::OpenPgp => "Fingerabdruck",
                Method::Smime => "SHA-256",
            },
            fpr,
        ));
        if let Some(at) = report.signed_at {
            col = col.push(line("Signiert am", date(at)));
        }
        if let Some(cert) = report.signer.as_ref().and_then(|s| s.cert.as_ref()) {
            col = col.push(line("Inhaber", cert.subject.clone()));
            col = col.push(line("Aussteller", cert.issuer.clone()));
            col = col.push(line("Gültig bis", date(cert.not_after)));
        } else if let Some(exp) = report.signer.as_ref().and_then(|s| s.expires) {
            col = col.push(line("Gültig bis", date(exp)));
        }
        for note in notes(report) {
            col = col.push(ui.text(note, scale.meta, p.text_secondary));
        }
        let mut actions = row![].spacing(ui.gap(2));
        let mut has_action = false;
        // Schlüssel fehlt: in den Verzeichnissen suchen (nur auf Klick, ADR 0023).
        if report.verdict == Verdict::NoPublicKey && report.method == Method::OpenPgp {
            let b = if reader.seal.lookup_busy {
                button(ui.text(tr(LOOKUP_SIGNER_BUSY), scale.list, p.text_secondary))
            } else {
                button(ui.text(tr(LOOKUP_SIGNER), scale.list, p.text)).on_press(msg(
                    ReaderMsg::LookupSigner(report.signer_id.clone(), sender.map(str::to_owned)),
                ))
            };
            actions = actions.push(
                b.padding([ui.gap(1), ui.gap(3)])
                    .style(style::secondary_button(p, t.radius.small)),
            );
            has_action = true;
        }
        if let Some(signer) = &report.signer {
            let key = signer.key.clone();
            let (label, on) = match (report.method, report.notes.verified) {
                (Method::OpenPgp, false) => (MARK_VERIFIED, true),
                (Method::OpenPgp, true) => (UNMARK_VERIFIED, false),
                (Method::Smime, false) => (TRUST_CERT, true),
                (Method::Smime, true) => (UNTRUST_CERT, false),
            };
            let offer = report.verdict != Verdict::Invalid
                && (report.method == Method::OpenPgp
                    || report.notes.untrusted_chain
                    || report.notes.verified);
            if offer {
                actions = actions.push(
                    button(ui.text(tr(label), scale.list, p.text))
                        .padding([ui.gap(1), ui.gap(3)])
                        .on_press(msg(ReaderMsg::Trust(key.clone(), on)))
                        .style(style::secondary_button(p, t.radius.small)),
                );
                has_action = true;
            }
            if report.notes.key_changed
                && let Some(email) = signer.emails.first()
            {
                actions = actions.push(
                    button(ui.text(tr(ACCEPT_KEY), scale.list, p.text))
                        .padding([ui.gap(1), ui.gap(3)])
                        .on_press(msg(ReaderMsg::AcceptKey(email.clone(), key)))
                        .style(style::secondary_button(p, t.radius.small)),
                );
                has_action = true;
            }
        }
        if has_action {
            col = col.push(actions);
        }
        if let Some(note) = &reader.seal.lookup_note {
            col = col.push(ui.text(note.as_str(), scale.meta, p.text_secondary));
        }
    }
    if let Some(key) = &status.encrypted {
        if !status.signatures.is_empty() {
            col = col.push(ui.hline());
        }
        col = col.push(
            row![
                ui.icon(Icon::Lock, t.size.icon_regular, p.accent_text),
                ui.text(
                    format!("{} · {}", tr(ENCRYPTED), method_name(key.method)),
                    scale.list_unread,
                    p.accent_text
                )
            ]
            .spacing(ui.gap(1))
            .align_y(Alignment::Center),
        );
        col = col.push(line("Entschlüsselt mit", key_label(key)));
        col = col.push(ui.text(
            tr(
                "Der entschlüsselte Inhalt bleibt im Arbeitsspeicher; Franko speichert ihn nicht \
                und die Suche findet ihn nicht.",
            ),
            scale.meta,
            p.text_secondary,
        ));
    }
    container(col)
        .padding([ui.gap(3), ui.gap(4)])
        .width(Length::Fill)
        .style(style::card(p.background, p.border, t.radius.large))
        .into()
}

fn unlock<'a>(
    ui: Ui<'a>,
    reader: &'a Reader,
    keys: &'a [KeyInfo],
    pane: Pane,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let msg = move |m: ReaderMsg| Message::Reader(pane, m);
    let names: Vec<String> = keys
        .iter()
        .map(|k| match k.user_ids.first() {
            Some(uid) => format!("{uid} ({})", key_label(&k.key)),
            None => key_label(&k.key),
        })
        .collect();
    let mut col =
        column![
            row![
            ui.icon(Icon::Lock, t.size.icon_regular, p.accent_text),
            ui.text(
                tr("Diese Mail ist verschlüsselt. Gib die Passphrase deines Schlüssels ein, um \
                    sie zu lesen."),
                scale.list,
                p.text
            )
            .width(Length::Fill)
        ]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
            ui.text(names.join(", "), scale.meta, p.text_secondary),
        ]
        .spacing(ui.gap(2));
    let mut unlock = button(ui.text(tr(UNLOCK_BUTTON), scale.list, p.on_accent))
        .padding([ui.gap(1), ui.gap(3)])
        .style(style::primary_button(p, t.radius.small));
    if !reader.seal.passphrase.is_empty() && !reader.seal.busy {
        unlock = unlock.on_press(msg(ReaderMsg::Unlock));
    }
    col = col.push(
        row![
            text_input(tr("Passphrase"), reader.seal.passphrase.as_str())
                .id(passphrase_id(pane))
                .secure(true)
                .on_input(move |v| msg(ReaderMsg::Passphrase(v)))
                .on_submit(msg(ReaderMsg::Unlock))
                .padding([ui.gap(1) + 2.0, ui.gap(2)])
                .size(scale.mail_body.size)
                .width(Length::Fixed(320.0))
                .style(style::input(p, t.radius.medium)),
            unlock,
            Space::new().width(Length::Fill),
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center),
    );
    col = col.push(super::controls::check(
        ui,
        tr(REMEMBER),
        reader.seal.remember,
        msg(ReaderMsg::Remember(!reader.seal.remember)),
    ));
    if let Some(e) = &reader.seal.error {
        col = col.push(ui.text(e.as_str(), scale.meta, p.danger));
    }
    container(col)
        .padding([ui.gap(3), ui.gap(4)])
        .width(Length::Fill)
        .style(style::card(p.background, p.border, t.radius.large))
        .into()
}
