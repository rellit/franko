//! Fenster „Konto hinzufügen“ (M02: manuelle Einrichtung) mit Zertifikatsdialog.

use franko_core::account::{AuthMethod, Protocol, Security};
use franko_core::i18n::{tr, trf};
use iced::widget::{
    Space, button, center, column, container, opaque, pick_list, row, scrollable, stack, text_input,
};
use iced::{Alignment, Color, Element, Length};

use super::{Ui, style};
use crate::app::Message;
use crate::icons::Icon;
use crate::wizard::{Field, TestStatus, Wizard, WizardMessage};

/// Widget-IDs der Eingabefelder (für Tests und Fokus).
pub mod ids {
    pub const NAME: &str = "konto-name";
    pub const ADDRESS: &str = "konto-adresse";
    pub const PASSWORD: &str = "konto-passwort";
    pub const SMTP_PASSWORD: &str = "smtp-passwort";
    pub const IMAP_HOST: &str = "imap-server";
    pub const IMAP_PORT: &str = "imap-port";
    pub const IMAP_USER: &str = "imap-benutzer";
    pub const SMTP_HOST: &str = "smtp-server";
    pub const SMTP_PORT: &str = "smtp-port";
    pub const SMTP_USER: &str = "smtp-benutzer";
}

/// Beschriftungen, auf die Tests und Hilfe sich beziehen.
pub const TEST_BUTTON: &str = "Verbindung testen";
pub const FINISH_BUTTON: &str = "Fertig";
pub const TRUST_BUTTON: &str = "Diesem Zertifikat vertrauen";
pub const CERT_TITLE: &str = "Zertifikat nicht vertrauenswürdig";
pub const PLAINTEXT_ACK: &str = "Ich habe die Warnung verstanden";

fn msg(m: WizardMessage) -> Message {
    Message::Wizard(m)
}

/// Eintrag der Verfahrensauswahl.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AuthChoice(AuthMethod);

impl std::fmt::Display for AuthChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.label())
    }
}

pub fn view<'a>(ui: Ui<'a>, w: &'a Wizard) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;

    let field = move |label: &'a str,
                      id: &'static str,
                      placeholder: &'a str,
                      value: &'a str,
                      on: Field,
                      secure: bool| {
        column![
            ui.text(label, scale.meta, p.text_secondary),
            text_input(placeholder, value)
                .id(id)
                .on_input(move |v| msg(WizardMessage::Edit(on, v)))
                .secure(secure)
                .padding([ui.gap(1) + 2.0, ui.gap(2)])
                .size(scale.mail_body.size)
                .style(style::input(p, t.radius.medium)),
        ]
        .spacing(ui.gap(0))
        .width(Length::Fill)
    };

    let section = move |title: &'a str| ui.text(title, scale.label, p.text_tertiary);

    let sender = column![
        section(tr("ABSENDER")),
        row![
            field(
                "Name",
                ids::NAME,
                tr("So sehen dich Empfänger"),
                &w.name,
                Field::Name,
                false
            ),
            field(
                tr("E-Mail-Adresse"),
                ids::ADDRESS,
                tr("name@beispiel.de"),
                &w.address,
                Field::Address,
                false
            ),
        ]
        .spacing(ui.gap(3)),
        field(
            tr("Passwort"),
            ids::PASSWORD,
            tr("Passwort oder App-Passwort"),
            &w.password,
            Field::Password,
            true
        ),
    ]
    .spacing(ui.gap(2));

    let server = move |protocol: Protocol| -> Element<'a, Message> {
        let s = w.server(protocol);
        let (title, host_id, port_id, user_id, placeholder) = match protocol {
            Protocol::Imap => (
                tr("POSTEINGANG (IMAP)"),
                ids::IMAP_HOST,
                ids::IMAP_PORT,
                ids::IMAP_USER,
                tr("imap.beispiel.de"),
            ),
            Protocol::Smtp => (
                tr("POSTAUSGANG (SMTP)"),
                ids::SMTP_HOST,
                ids::SMTP_PORT,
                ids::SMTP_USER,
                tr("smtp.beispiel.de"),
            ),
        };
        let security = move |label: &'a str, value: Security| {
            let selected = s.security == value;
            button(ui.text(
                label,
                if selected {
                    scale.list_unread
                } else {
                    scale.list
                },
                if selected {
                    p.accent_text
                } else {
                    p.text_secondary
                },
            ))
            .padding([ui.gap(1), ui.gap(2)])
            .on_press(msg(WizardMessage::Security(protocol, value)))
            .style(style::chip(p, selected))
        };
        let auth = pick_list(
            AuthMethod::ALL.map(AuthChoice).to_vec(),
            Some(AuthChoice(s.auth)),
            move |c: AuthChoice| msg(WizardMessage::Auth(protocol, c.0)),
        )
        .text_size(scale.mail_body.size)
        .padding([ui.gap(1) + 2.0, ui.gap(2)])
        .width(Length::Fill)
        .style(style::select(p, t.radius.medium))
        .menu_style(style::menu(p, t.radius.medium));

        let mut col = column![
            section(title),
            row![
                field(
                    "Server",
                    host_id,
                    placeholder,
                    &s.host,
                    Field::Host(protocol),
                    false
                ),
                container(field(
                    "Port",
                    port_id,
                    "",
                    &s.port,
                    Field::Port(protocol),
                    false
                ))
                .width(110),
            ]
            .spacing(ui.gap(3)),
            column![
                ui.text(tr("Verschlüsselung"), scale.meta, p.text_secondary),
                row![
                    security("TLS", Security::Tls),
                    security("STARTTLS", Security::StartTls),
                    security(tr("Keine Verschlüsselung"), Security::None),
                ]
                .spacing(ui.gap(1)),
            ]
            .spacing(ui.gap(0)),
            row![
                field(
                    tr("Benutzername"),
                    user_id,
                    tr("meist die E-Mail-Adresse"),
                    &s.username,
                    Field::Username(protocol),
                    false
                ),
                column![ui.text(tr("Anmeldung"), scale.meta, p.text_secondary), auth]
                    .spacing(ui.gap(0))
                    .width(220),
            ]
            .spacing(ui.gap(3))
            .align_y(Alignment::End),
        ]
        .spacing(ui.gap(2));

        if protocol == Protocol::Smtp {
            col = col.push(check(
                ui,
                tr("Gleiches Passwort wie für den Posteingang"),
                w.smtp_same_password,
                msg(WizardMessage::SmtpSamePassword(!w.smtp_same_password)),
            ));
            if !w.smtp_same_password {
                col = col.push(field(
                    tr("Passwort für den Postausgang"),
                    ids::SMTP_PASSWORD,
                    "",
                    &w.smtp_password,
                    Field::SmtpPassword,
                    true,
                ));
            }
        }
        col.push(status(ui, &s.status)).into()
    };

    let mut body = column![
        ui.text(tr("Konto hinzufügen"), scale.preview_subject, p.text),
        ui.text(
            tr("Trage die Angaben deines Anbieters ein. Du findest sie in dessen Hilfe."),
            scale.meta,
            p.text_secondary
        ),
        sender,
        ui.hline(),
        server(Protocol::Imap),
        ui.hline(),
        server(Protocol::Smtp),
    ]
    .spacing(ui.gap(4))
    .padding(ui.gap(5));

    if w.plaintext_chosen() {
        body =
            body.push(
                container(
                    column![
                    row![
                        ui.icon(Icon::TriangleAlert, t.size.icon_regular, p.warning_text),
                        ui.text(tr("Verbindung ohne Verschlüsselung"), scale.section, p.warning_text),
                    ]
                    .spacing(ui.gap(2))
                    .align_y(Alignment::Center),
                    ui.text(
                        tr("Passwort und Mails gehen lesbar über das Netz. Nutze das nur für einen \
                         Server auf deinem eigenen Rechner, etwa eine lokale Bridge."),
                        scale.meta,
                        p.warning_text
                    ),
                    check(
                        ui,
                        tr(PLAINTEXT_ACK),
                        w.plaintext_ack,
                        msg(WizardMessage::PlaintextAck(!w.plaintext_ack))
                    ),
                ]
                    .spacing(ui.gap(2)),
                )
                .padding(ui.gap(3))
                .width(Length::Fill)
                .style(style::card(
                    p.warning_background,
                    p.warning,
                    t.radius.medium,
                )),
            );
    }
    if !w.problems.is_empty() {
        let mut list = column![].spacing(ui.gap(0));
        for problem in &w.problems {
            list = list.push(ui.text(problem.as_str(), scale.meta, p.danger));
        }
        body = body.push(list);
    }

    let testing = w.imap.status == TestStatus::Running || w.smtp.status == TestStatus::Running;
    let footer = row![
        button(ui.text(tr("Abbrechen"), scale.list, p.text))
            .padding([ui.gap(1) + 2.0, ui.gap(3)])
            .on_press(msg(WizardMessage::Cancel))
            .style(style::secondary_button(p, t.radius.medium)),
        Space::new().width(Length::Fill),
        button(ui.text(tr(TEST_BUTTON), scale.list, p.text))
            .padding([ui.gap(1) + 2.0, ui.gap(3)])
            .on_press_maybe((!testing && !w.saving).then_some(msg(WizardMessage::Test)))
            .style(style::secondary_button(p, t.radius.medium)),
        button(ui.text(tr(FINISH_BUTTON), scale.section, p.on_accent))
            .padding([ui.gap(1) + 2.0, ui.gap(4)])
            .on_press_maybe((!w.saving).then_some(msg(WizardMessage::Finish)))
            .style(style::primary_button(p, t.radius.medium)),
    ]
    .spacing(ui.gap(2))
    .align_y(Alignment::Center);

    let page = column![
        ui.grip(scrollable(body).height(Length::Fill)),
        ui.hline(),
        container(footer).padding([ui.gap(3), ui.gap(5)]),
    ];
    let base = container(page)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(style::surface(p.background, p.text));

    match w.current_certificate() {
        None => base.into(),
        Some((_, info)) => {
            // Alle Server, die genau dieses Zertifikat vorgelegt haben.
            let servers = w
                .pending_certs
                .iter()
                .filter(|(_, i)| i.fingerprint == info.fingerprint)
                .map(|(protocol, _)| {
                    let s = w.server(*protocol);
                    format!(
                        "{}:{} ({})",
                        s.host.trim(),
                        s.port,
                        protocol_name(*protocol)
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            let dialog = certificate_dialog(ui, &servers, info);
            stack![
                base,
                opaque(center(dialog).padding(ui.gap(5)).style(style::fill(Color {
                    a: 0.45,
                    ..Color::BLACK
                }))),
            ]
            .into()
        }
    }
}

/// Fingerabdruck in zwei Zeilen zu je 16 Bytes (er enthält keine Stellen zum Umbrechen).
fn fingerprint_lines(grouped: &str) -> String {
    match grouped.char_indices().nth(16 * 3) {
        Some((i, _)) => format!("{}\n{}", grouped[..i].trim_end_matches(':'), &grouped[i..]),
        None => grouped.to_owned(),
    }
}

fn protocol_name(p: Protocol) -> &'static str {
    match p {
        Protocol::Imap => "IMAP",
        Protocol::Smtp => "SMTP",
    }
}

/// Ankreuzzeile als ganzer Knopf (wie die Optionen in den Einstellungen).
fn check<'a>(ui: Ui<'a>, label: &'a str, checked: bool, on: Message) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let mark = container(if checked {
        Element::from(ui.icon(Icon::Check, 12.0, p.on_accent))
    } else {
        Element::from(Space::new())
    })
    .center(16)
    .style(style::card(
        if checked { p.accent } else { p.background },
        if checked { p.accent } else { p.border },
        4.0,
    ));
    button(
        row![mark, ui.text(label, t.typography.scale.list, p.text)]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
    )
    .padding([ui.gap(0), ui.gap(1)])
    .on_press(on)
    .style(style::flat_button(p, t.radius.small))
    .into()
}

fn status<'a>(ui: Ui<'a>, status: &'a TestStatus) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let (icon, color, text) = match status {
        TestStatus::Idle => return Space::new().height(0).into(),
        TestStatus::Running => (Icon::RefreshCw, p.text_secondary, tr("Verbinde …")),
        TestStatus::Ok(s) => (Icon::CircleCheck, p.success, s.as_str()),
        TestStatus::Failed(s) => (Icon::TriangleAlert, p.danger, s.as_str()),
    };
    row![
        ui.icon(icon, t.size.icon_small, color),
        ui.text(text, scale.meta, color).width(Length::Fill),
    ]
    .spacing(ui.gap(1))
    .align_y(Alignment::Start)
    .into()
}

fn certificate_dialog<'a>(
    ui: Ui<'a>,
    server: &str,
    info: &'a franko_net::CertInfo,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let line = move |label: &'a str, value: String| {
        row![
            container(ui.text(label, scale.meta, p.text_secondary)).width(130),
            ui.text(value, scale.meta, p.text).width(Length::Fill),
        ]
        .spacing(ui.gap(2))
    };
    let validity = if info.not_before.is_empty() {
        tr("unbekannt").to_owned()
    } else {
        trf(
            "{from} bis {until}",
            &[("from", &info.not_before), ("until", &info.not_after)],
        )
    };
    let content = column![
        row![
            ui.icon(Icon::ShieldAlert, t.size.icon_regular + 4.0, p.danger),
            ui.text(tr(CERT_TITLE), scale.preview_subject, p.text),
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center),
        column![
            line("Server", server.to_owned()),
            line("Problem", info.problem.to_string()),
            line(tr("Ausgestellt für"), info.subject.clone()),
            line(tr("Aussteller"), info.issuer.clone()),
            line(tr("Gültig"), validity),
            line("SHA-256", fingerprint_lines(&info.fingerprint.grouped())),
        ]
        .spacing(ui.gap(1)),
        ui.text(
            tr(
                "Vertraue diesem Zertifikat nur, wenn du den Fingerabdruck mit einer \
             vertrauenswürdigen Quelle verglichen hast, etwa mit den Angaben deines \
             Administrators. Franko merkt es sich nur für dieses Konto und fragt erneut, \
             wenn sich das Zertifikat ändert."
            ),
            scale.meta,
            p.text_secondary
        ),
        row![
            Space::new().width(Length::Fill),
            button(ui.text(tr(TRUST_BUTTON), scale.list, p.text))
                .padding([ui.gap(1) + 2.0, ui.gap(3)])
                .on_press(msg(WizardMessage::TrustCertificate))
                .style(style::secondary_button(p, t.radius.medium)),
            button(ui.text(tr("Abbrechen"), scale.section, p.on_accent))
                .padding([ui.gap(1) + 2.0, ui.gap(4)])
                .on_press(msg(WizardMessage::RejectCertificate))
                .style(style::primary_button(p, t.radius.medium)),
        ]
        .spacing(ui.gap(2)),
    ]
    .spacing(ui.gap(3));
    container(content)
        .padding(ui.gap(5))
        .max_width(620)
        .style(style::card(p.background, p.border, t.radius.large))
        .into()
}
