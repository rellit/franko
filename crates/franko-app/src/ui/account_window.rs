//! Fenster „Konto hinzufügen“ bzw. „Server ändern“: Suche der Einstellungen (M13), manuelle
//! Einrichtung (M02), Client-Zertifikat, Anmeldung im Browser (OAuth2) und Zertifikatsdialog.

use franko_core::account::{AuthMethod, Protocol, Security};
use franko_core::i18n::{tr, trf};
use iced::widget::{
    Space, button, center, column, container, opaque, pick_list, row, scrollable, stack, text_input,
};
use iced::{Alignment, Color, Element, Length};

use super::{Ui, style};
use crate::app::Message;
use crate::icons::Icon;
use crate::wizard::{Field, SignIn, Step, TestStatus, Wizard, WizardMessage};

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
    pub const IMAP_CERT: &str = "imap-zertifikat";
    pub const IMAP_KEY: &str = "imap-schluessel";
    pub const IMAP_CERT_PASS: &str = "imap-zertifikat-passphrase";
    pub const SMTP_CERT: &str = "smtp-zertifikat";
    pub const SMTP_KEY: &str = "smtp-schluessel";
    pub const SMTP_CERT_PASS: &str = "smtp-zertifikat-passphrase";
    pub const OAUTH_AUTH_URL: &str = "oauth-anmeldeseite";
    pub const OAUTH_TOKEN_URL: &str = "oauth-token-adresse";
    pub const OAUTH_CLIENT_ID: &str = "oauth-client-id";
    pub const OAUTH_SCOPES: &str = "oauth-bereiche";
    pub const OAUTH_CLIENT_SECRET: &str = "oauth-client-secret";
}

/// Beschriftungen, auf die Tests und Hilfe sich beziehen.
pub const TEST_BUTTON: &str = "Verbindung testen";
pub const FINISH_BUTTON: &str = "Fertig";
pub const TRUST_BUTTON: &str = "Diesem Zertifikat vertrauen";
pub const CERT_TITLE: &str = "Zertifikat nicht vertrauenswürdig";
pub const PLAINTEXT_ACK: &str = "Ich habe die Warnung verstanden";
pub const NEXT_BUTTON: &str = "Weiter";
pub const MANUAL_BUTTON: &str = "Manuell einrichten";
pub const USE_CERT: &str = "Client-Zertifikat verwenden";
pub const CHOOSE_FILE: &str = "Datei wählen …";
pub const SIGN_IN_BUTTON: &str = "Im Browser anmelden";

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

    let needs_password = w.imap.needs_password() || w.smtp.needs_password();
    let password_hint = if w.editing.is_some() {
        tr("Leer lassen, um das gespeicherte zu behalten")
    } else {
        tr("Passwort oder App-Passwort")
    };
    let mut sender = column![section(tr("ABSENDER"))].spacing(ui.gap(2));
    if w.editing.is_none() {
        sender = sender.push(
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
        );
    } else {
        sender = sender.push(ui.text(format!("{} <{}>", w.name, w.address), scale.list, p.text));
    }
    if needs_password || w.step != Step::Servers {
        sender = sender.push(field(
            tr("Passwort"),
            ids::PASSWORD,
            password_hint,
            &w.password,
            Field::Password,
            true,
        ));
        if let Some(page) = w.app_password_page() {
            sender = sender.push(super::app_password_hint(ui, page));
        }
    }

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
        let (cert_id, key_id, pass_id) = match protocol {
            Protocol::Imap => (ids::IMAP_CERT, ids::IMAP_KEY, ids::IMAP_CERT_PASS),
            Protocol::Smtp => (ids::SMTP_CERT, ids::SMTP_KEY, ids::SMTP_CERT_PASS),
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

        col = col.push(check(
            ui,
            tr(USE_CERT),
            s.use_cert,
            msg(WizardMessage::UseCert(protocol, !s.use_cert)),
        ));
        if s.use_cert {
            let choose = move |key: bool| {
                button(ui.text(tr(CHOOSE_FILE), scale.list, p.text))
                    .padding([ui.gap(1) + 2.0, ui.gap(2)])
                    .on_press(msg(WizardMessage::ChooseFile(protocol, key)))
                    .style(style::secondary_button(p, t.radius.medium))
            };
            col = col.push(
                column![
                    row![
                        field(
                            tr("Zertifikat (PKCS#12 oder PEM)"),
                            cert_id,
                            tr("Pfad zur Datei"),
                            &s.cert_path,
                            Field::CertPath(protocol),
                            false
                        ),
                        choose(false),
                    ]
                    .spacing(ui.gap(2))
                    .align_y(Alignment::End),
                    row![
                        field(
                            tr("Schlüsseldatei (nur PEM, falls getrennt)"),
                            key_id,
                            tr("leer: im Zertifikat enthalten"),
                            &s.key_path,
                            Field::KeyPath(protocol),
                            false
                        ),
                        choose(true),
                    ]
                    .spacing(ui.gap(2))
                    .align_y(Alignment::End),
                    field(
                        tr("Passphrase"),
                        pass_id,
                        if w.editing.is_some() {
                            tr("Leer lassen, um die gespeicherte zu behalten")
                        } else {
                            tr("leer, wenn die Datei nicht geschützt ist")
                        },
                        &s.cert_passphrase,
                        Field::CertPassphrase(protocol),
                        true
                    ),
                    ui.text(
                        tr(
                            "Ungeschützte Schlüssel legt Franko als geschützte Kopie im \
                            Datenverzeichnis ab; die Passphrase kommt in den Schlüsselbund."
                        ),
                        scale.meta,
                        p.text_tertiary
                    ),
                ]
                .spacing(ui.gap(2)),
            );
        }
        if !s.trusted.is_empty() {
            let mut list = column![ui.text(
                tr("Vertrauenswürdige Zertifikate"),
                scale.meta,
                p.text_secondary
            )]
            .spacing(ui.gap(1));
            for (i, fp) in s.trusted.iter().enumerate() {
                list = list.push(
                    row![
                        ui.text(
                            format!("SHA-256 {}", fingerprint_lines(&fp.grouped())),
                            scale.meta,
                            p.text
                        )
                        .width(Length::Fill),
                        button(ui.text(tr("Entfernen"), scale.list, p.text))
                            .padding([ui.gap(0), ui.gap(2)])
                            .on_press(msg(WizardMessage::Untrust(protocol, i)))
                            .style(style::secondary_button(p, t.radius.medium)),
                    ]
                    .spacing(ui.gap(2))
                    .align_y(Alignment::Center),
                );
            }
            col = col.push(list);
        }
        if protocol == Protocol::Smtp && s.needs_password() {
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
        col = col.push(status(ui, &s.status));
        // Das Passwortfeld samt Hinweis steht oben und ist hier oft schon hinausgescrollt.
        if let Some(page) = w.rejected_app_password(protocol) {
            col = col.push(super::app_password_button(ui, page));
        }
        col.into()
    };

    let title = if w.editing.is_some() {
        tr("Server ändern")
    } else {
        tr("Konto hinzufügen")
    };
    let intro = match w.step {
        Step::Start | Step::Searching => tr(
            "Gib deine Adresse und dein Passwort ein. Franko sucht die Einstellungen deines \
             Anbieters; du kannst sie danach prüfen und ändern.",
        ),
        Step::Servers if w.editing.is_some() => tr(
            "Ändere Server und Anmeldung. Franko verbindet sich danach neu; Mails und Ordner \
             bleiben.",
        ),
        Step::Servers => {
            tr("Trage die Angaben deines Anbieters ein. Du findest sie in dessen Hilfe.")
        }
    };
    let mut body = column![
        ui.text(title, scale.preview_subject, p.text),
        ui.text(intro, scale.meta, p.text_secondary),
        sender,
    ]
    .spacing(ui.gap(4))
    .padding(ui.gap(5));
    if w.step == Step::Searching {
        body = body.push(busy(ui, tr("Suche die Einstellungen deines Anbieters …")));
    }
    if w.step == Step::Servers {
        if let Some(note) = found(ui, w) {
            body = body.push(note);
        }
        body = body.push(ui.hline());
        body = body.push(server(Protocol::Imap));
        body = body.push(ui.hline());
        body = body.push(server(Protocol::Smtp));
        if w.uses_oauth() {
            body = body.push(ui.hline());
            body = body.push(oauth(ui, w));
        }
    }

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
    let cancel = button(ui.text(tr("Abbrechen"), scale.list, p.text))
        .padding([ui.gap(1) + 2.0, ui.gap(3)])
        .on_press(msg(WizardMessage::Cancel))
        .style(style::secondary_button(p, t.radius.medium));
    let footer = match w.step {
        Step::Start | Step::Searching => row![
            cancel,
            Space::new().width(Length::Fill),
            button(ui.text(tr(MANUAL_BUTTON), scale.list, p.text))
                .padding([ui.gap(1) + 2.0, ui.gap(3)])
                .on_press(msg(WizardMessage::Manual))
                .style(style::secondary_button(p, t.radius.medium)),
            button(ui.text(tr(NEXT_BUTTON), scale.section, p.on_accent))
                .padding([ui.gap(1) + 2.0, ui.gap(4)])
                .on_press_maybe((w.step == Step::Start).then_some(msg(WizardMessage::Next)))
                .style(style::primary_button(p, t.radius.medium)),
        ],
        Step::Servers => row![
            cancel,
            Space::new().width(Length::Fill),
            button(ui.text(tr(TEST_BUTTON), scale.list, p.text))
                .padding([ui.gap(1) + 2.0, ui.gap(3)])
                .on_press_maybe((!testing && !w.saving).then_some(msg(WizardMessage::Test)))
                .style(style::secondary_button(p, t.radius.medium)),
            button(ui.text(tr(FINISH_BUTTON), scale.section, p.on_accent))
                .padding([ui.gap(1) + 2.0, ui.gap(4)])
                .on_press_maybe((!w.saving).then_some(msg(WizardMessage::Finish)))
                .style(style::primary_button(p, t.radius.medium)),
        ],
    }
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

/// Laufende Arbeit mit Text.
fn busy<'a>(ui: Ui<'a>, text: &'a str) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    row![
        ui.icon(Icon::RefreshCw, t.size.icon_small, p.text_secondary),
        ui.text(text, t.typography.scale.meta, p.text_secondary),
    ]
    .spacing(ui.gap(1))
    .align_y(Alignment::Center)
    .into()
}

/// Woher der Vorschlag stammt bzw. dass nichts gefunden wurde.
fn found<'a>(ui: Ui<'a>, w: &'a Wizard) -> Option<Element<'a, Message>> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let mut col = column![].spacing(ui.gap(1));
    if let Some((source, insecure)) = &w.found {
        col = col.push(
            row![
                ui.icon(Icon::CircleCheck, t.size.icon_small, p.success),
                ui.text(
                    trf("Gefunden: {source}", &[("source", source)]),
                    scale.meta,
                    p.text
                ),
            ]
            .spacing(ui.gap(1))
            .align_y(Alignment::Center),
        );
        if *insecure {
            col = col.push(ui.text(
                tr(
                    "Diese Einstellungen kamen unverschlüsselt (HTTP) und könnten unterwegs \
                    verändert worden sein. Prüfe Server und Ports, bevor du sie verwendest.",
                ),
                scale.meta,
                p.warning_text,
            ));
        }
    } else if w.nothing_found {
        col = col.push(ui.text(
            tr("Franko hat keine Einstellungen gefunden. Trage die Angaben deines Anbieters ein."),
            scale.meta,
            p.text_secondary,
        ));
    } else {
        return None;
    }
    if w.oauth_offered && !w.uses_oauth() && w.app_password_page().is_none() {
        col = col.push(ui.text(
            tr(
                "Der Anbieter bietet die Anmeldung im Browser (OAuth2) an. Franko bringt dafür \
                noch keine eigene Kennung mit: Nutze ein App-Passwort oder wähle unter \
                „Anmeldung“ OAuth2 und trage die Angaben einer eigenen Registrierung ein.",
            ),
            scale.meta,
            p.text_secondary,
        ));
    }
    Some(col.into())
}

/// Abschnitt „Anmeldung im Browser (OAuth2)“.
fn oauth<'a>(ui: Ui<'a>, w: &'a Wizard) -> Element<'a, Message> {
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
    let state: Element<'a, Message> = match &w.sign_in {
        SignIn::Idle if w.editing.as_ref().is_some_and(|a| a.oauth2.is_some()) => ui
            .text(
                tr("Angemeldet. Neu anmelden nur, wenn du die Angaben änderst."),
                scale.meta,
                p.text_secondary,
            )
            .into(),
        SignIn::Idle => Space::new().into(),
        SignIn::Waiting => busy(ui, tr("Warte auf die Anmeldung im Browser …")),
        SignIn::Done => row![
            ui.icon(Icon::CircleCheck, t.size.icon_small, p.success),
            ui.text(tr("Angemeldet."), scale.meta, p.success),
        ]
        .spacing(ui.gap(1))
        .into(),
        SignIn::Failed(e) => ui.text(e.as_str(), scale.meta, p.danger).into(),
    };
    column![
        ui.text(
            tr("ANMELDUNG IM BROWSER (OAUTH2)"),
            scale.label,
            p.text_tertiary
        ),
        ui.text(
            tr(
                "Trage die Angaben aus der Registrierung beim Anbieter ein. Franko öffnet die \
                Anmeldeseite im Browser und speichert nur die Tokens im Schlüsselbund."
            ),
            scale.meta,
            p.text_secondary
        ),
        field(
            tr("Anmeldeseite"),
            ids::OAUTH_AUTH_URL,
            "https://…/authorize",
            &w.oauth_auth_url,
            Field::OAuthAuthUrl,
            false
        ),
        field(
            tr("Token-Adresse"),
            ids::OAUTH_TOKEN_URL,
            "https://…/token",
            &w.oauth_token_url,
            Field::OAuthTokenUrl,
            false
        ),
        row![
            field(
                "Client-ID",
                ids::OAUTH_CLIENT_ID,
                "",
                &w.oauth_client_id,
                Field::OAuthClientId,
                false
            ),
            field(
                tr("Client-Secret (falls verlangt)"),
                ids::OAUTH_CLIENT_SECRET,
                "",
                &w.oauth_client_secret,
                Field::OAuthClientSecret,
                true
            ),
        ]
        .spacing(ui.gap(3)),
        field(
            tr("Bereiche (durch Leerzeichen getrennt)"),
            ids::OAUTH_SCOPES,
            "",
            &w.oauth_scopes,
            Field::OAuthScopes,
            false
        ),
        row![
            button(ui.text(tr(SIGN_IN_BUTTON), scale.list, p.text))
                .padding([ui.gap(1) + 2.0, ui.gap(3)])
                .on_press_maybe(
                    (w.sign_in != SignIn::Waiting).then_some(msg(WizardMessage::SignIn))
                )
                .style(style::secondary_button(p, t.radius.medium)),
            state,
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center),
    ]
    .spacing(ui.gap(2))
    .into()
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
