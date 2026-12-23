//! Einstellungsseite „Schlüssel & Zertifikate“ (M12).

use franko_core::account::Account;
use franko_core::i18n::{current, tr, trf};
use franko_core::settings::{CryptoSettings, KeyDirectory, KeyOffers};
use franko_crypto::{KeyInfo, Method, PublishState, PublishTarget, RevocationReason, TofuRecord};
use franko_crypto::{KeySource, Offer};
use iced::widget::{Space, button, column, container, pick_list, row, text_input};
use iced::{Alignment, Element, Length};

use super::{Ui, controls, style};
use crate::app::Message;
use crate::app::keys::{KeysMsg, KeysPage};
use crate::app::own_keys::{OwnKeyMsg, missing_addresses};
use crate::crypto::{Crypto, method_name, target_name};
use crate::dates;
use crate::icons::Icon;

pub const TITLE: &str = "Schlüssel & Zertifikate";
pub const GENERATE: &str = "Schlüssel erzeugen";
pub const IMPORT: &str = "Importieren …";
pub const EXPORT_PUBLIC: &str = "Öffentlichen Schlüssel exportieren";
pub const EXPORT_CERT: &str = "Zertifikat exportieren";
pub const EXPORT_PRIVATE: &str = "Mit privatem Schlüssel exportieren";
pub const ATTACH: &str = "An Mail anhängen";
pub const DELETE: &str = "Löschen";
pub const DELETE_CONFIRM: &str = "Endgültig löschen";
pub const CANCEL: &str = "Abbrechen";
pub const MARK_VERIFIED: &str = "Als überprüft markieren";
pub const UNMARK_VERIFIED: &str = "Überprüfung zurücknehmen";
pub const TRUST: &str = "Zertifikat vertrauen";
pub const UNTRUST: &str = "Nicht mehr vertrauen";
pub const OFFERED: &str = "ANGEBOTENE SCHLÜSSEL";
pub const OFFER_ACCEPT: &str = "Schlüssel übernehmen";
pub const OFFER_REJECT: &str = "Nicht übernehmen";
pub const OFFER_REJECTED: &str = "Schlüssel nicht übernommen.";
pub const UNDO: &str = "Rückgängig";
pub const KEY_OFFERS: &str = "Schlüssel aus Mails";
pub const OFFERS_ASK: &str = "Nachfragen";
pub const OFFERS_ACCEPT: &str = "Automatisch übernehmen";
pub const OFFERS_NEVER: &str = "Nie";
pub const ENCRYPTING: &str = "VERSCHLÜSSELN";
pub const ENCRYPT_SUBJECT: &str = "Betreff verschlüsseln";
pub const DIRECTORIES: &str = "SCHLÜSSELVERZEICHNISSE";
pub const AUTO_LOOKUP: &str = "Automatisch suchen";
pub const REFRESH: &str = "Schlüssel regelmäßig aktualisieren";
pub const PUBLISH: &str = "Veröffentlichen …";
pub const PUBLISH_NOW: &str = "Veröffentlichen";
pub const EXTEND: &str = "Gültigkeit verlängern …";
pub const ADD_ADDRESS: &str = "Adresse hinzufügen";
pub const REVOKE: &str = "Widerrufen …";
pub const REVOKE_CONFIRM: &str = "Endgültig widerrufen";
pub const TRANSFER: &str = "Auf anderes Gerät übertragen …";
pub const EXPORT_WKD: &str = "WKD-Dateien exportieren";
pub const DONE: &str = "Fertig";

/// Erklärung je Ziel im Panel **Veröffentlichen …**.
pub fn target_hint(t: PublishTarget) -> &'static str {
    match t {
        PublishTarget::KeysOpenpgpOrg => tr(
            "Andere finden deinen Schlüssel über deine Adresse, sobald du sie per Mail bestätigst.",
        ),
        PublishTarget::Wks => tr(
            "Dein Mailanbieter veröffentlicht den Schlüssel unter deiner Domain. Franko schickt die \
            Anfrage per Mail, du bestätigst sie in Franko.",
        ),
        PublishTarget::Mailvelope => tr("Ebenfalls mit Bestätigung per Mail."),
        PublishTarget::Hkp => tr("Von diesem Server lässt sich der Schlüssel nie mehr löschen."),
    }
}

/// Gründe im Panel **Widerrufen …**.
pub fn reason_name(r: RevocationReason) -> &'static str {
    match r {
        RevocationReason::Compromised => tr("Kompromittiert"),
        RevocationReason::Superseded => tr("Ersetzt"),
        RevocationReason::Retired | RevocationReason::Unspecified => tr("Nicht mehr genutzt"),
    }
}

/// Erklärung je Verzeichnis.
pub fn directory_hint(d: KeyDirectory) -> &'static str {
    match d {
        KeyDirectory::Wkd => tr("Beim Mailanbieter der Adresse – bestätigt die Adresse."),
        KeyDirectory::Dane => {
            tr("Im DNS der Domain, nur mit geprüfter DNSSEC-Signatur – bestätigt die Adresse.")
        }
        KeyDirectory::KeysOpenpgpOrg => tr("Zeigt nur per Mail bestätigte Adressen."),
        KeyDirectory::Mailvelope => tr("Zeigt nur per Mail bestätigte Adressen."),
        KeyDirectory::Hkp => tr(
            "Prüft keine Adressen; Franko fragt dort nur nach Fingerabdrücken, Treffer sind Angebote.",
        ),
    }
}

/// Was die Seite braucht.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub crypto: Option<&'a Crypto>,
    pub page: &'a KeysPage,
    /// Dauerhafter Schlüsselbund vorhanden (sonst eigene Passphrase).
    pub keyring: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct IdentityChoice {
    index: usize,
    label: String,
}

impl std::fmt::Display for IdentityChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

fn date(ts: i64) -> String {
    dates::day_month_year(current(), &dates::fixed(ts))
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Gültigkeit als Text, mit Warnung bei Ablauf.
fn validity(key: &KeyInfo, now: i64) -> (String, bool) {
    if key.revoked {
        return (tr("Widerrufen").to_owned(), true);
    }
    match key.expires {
        Some(e) if key.expired_at(now) => {
            (trf("Abgelaufen am {date}", &[("date", &date(e))]), true)
        }
        Some(e) if key.expires_soon_at(now) => {
            (trf("Läuft bald ab: {date}", &[("date", &date(e))]), true)
        }
        Some(e) => (trf("Gültig bis {date}", &[("date", &date(e))]), false),
        None => (tr("Unbegrenzt gültig").to_owned(), false),
    }
}

/// Bestätigt (OpenPGP: Fingerabdruck verglichen; S/MIME: Zertifikat vertraut)?
fn verified(key: &KeyInfo, tofu: &[TofuRecord]) -> bool {
    match key.key.method {
        Method::OpenPgp => tofu
            .iter()
            .any(|r| r.fingerprint == key.key.fingerprint && r.verified),
        Method::Smime => key.cert.as_ref().is_some_and(|c| c.trusted),
    }
}

pub fn view<'a>(
    ui: Ui<'a>,
    accounts: &'a [Account],
    settings: &'a CryptoSettings,
    ctx: Context<'a>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let msg = Message::Keys;
    let page = ctx.page;
    let Some(crypto) = ctx.crypto else {
        return ui
            .text(
                tr("Die Schlüsselablage ist nicht verfügbar."),
                scale.list,
                p.text_secondary,
            )
            .into();
    };
    let now = now();
    let all = crypto.list();
    let tofu = crypto.tofu_records();

    let small_button = move |label: &str, m: Option<KeysMsg>| {
        button(ui.text(label.to_owned(), scale.meta, p.text))
            .padding([ui.gap(0) + 2.0, ui.gap(2)])
            .on_press_maybe(m.map(msg))
            .style(style::secondary_button(p, t.radius.small))
    };
    let section = move |label: &str| ui.text(label.to_owned(), scale.label, p.text_tertiary);
    let badge = move |method: Method| {
        container(ui.text(method_name(method), scale.meta, p.accent_text))
            .padding([0.0, ui.gap(1)])
            .style(style::card(p.selection, p.selection, t.radius.small))
    };

    let mut col =
        column![
        ui.text(tr(TITLE), scale.section, p.text),
        ui.text(
            tr("Mit eigenen Schlüsseln signierst du Mails und liest an dich verschlüsselte Mails. \
                Schlüssel anderer brauchst du, um ihnen verschlüsselt zu schreiben."),
            scale.list,
            p.text_secondary,
        ),
    ]
        .spacing(ui.gap(3));

    // Eigene Schlüssel.
    col = col.push(section(tr("EIGENE SCHLÜSSEL")));
    let own: Vec<&KeyInfo> = all.iter().filter(|k| k.has_secret).collect();
    if own.is_empty() {
        col = col.push(ui.text(
            tr(
                "Noch kein eigener Schlüssel. Erzeuge einen OpenPGP-Schlüssel oder importiere \
                einen Schlüssel bzw. ein S/MIME-Zertifikat (PKCS#12).",
            ),
            scale.list,
            p.text_secondary,
        ));
    }
    for key in own {
        let extra = (key.key.method == Method::OpenPgp).then(|| {
            own_pgp(
                ui,
                key,
                page,
                crypto,
                missing_addresses(accounts, crypto, key),
                now,
                &small_button,
            )
        });
        col = col.push(key_card(
            ui,
            key,
            &tofu,
            page,
            now,
            true,
            badge(key.key.method).into(),
            &small_button,
            extra,
        ));
    }

    // Erzeugen und importieren.
    let identities = crate::compose::identities(accounts);
    let choices: Vec<IdentityChoice> = identities
        .iter()
        .enumerate()
        .filter_map(|(index, (a, i))| {
            let identity = accounts.get(*a)?.identities.get(*i)?;
            (!identity.address.is_empty()).then(|| IdentityChoice {
                index,
                label: if identity.name.is_empty() {
                    identity.address.clone()
                } else {
                    format!("{} <{}>", identity.name, identity.address)
                },
            })
        })
        .collect();
    let selected = page
        .generate_for
        .and_then(|n| choices.iter().find(|c| c.index == n).cloned())
        .or_else(|| choices.first().cloned());
    let can_generate = selected.is_some() && !page.busy;
    let mut actions = row![
        pick_list(choices, selected, |c: IdentityChoice| Message::Keys(
            KeysMsg::GenerateFor(c.index)
        ))
        .text_size(scale.list.size)
        .padding([ui.gap(1), ui.gap(2)])
        .width(Length::Fixed(320.0))
        .style(style::select(p, t.radius.medium))
        .menu_style(style::menu(p, t.radius.small)),
        button(ui.text(tr(GENERATE), scale.list, p.on_accent))
            .padding([ui.gap(1), ui.gap(3)])
            .on_press_maybe(can_generate.then(|| msg(KeysMsg::Generate)))
            .style(style::primary_button(p, t.radius.medium)),
        Space::new().width(Length::Fill),
        button(ui.text(tr(IMPORT), scale.list, p.text))
            .padding([ui.gap(1), ui.gap(3)])
            .on_press_maybe((!page.busy).then(|| msg(KeysMsg::Import)))
            .style(style::secondary_button(p, t.radius.medium)),
    ]
    .spacing(ui.gap(2))
    .align_y(Alignment::Center);
    if page.busy {
        actions = actions.push(ui.text(tr("Bitte warten …"), scale.meta, p.text_secondary));
    }
    col = col.push(actions);
    if !ctx.keyring {
        col =
            col.push(
                column![
                ui.text(
                    tr("Es gibt keinen Schlüsselbund. Neue eigene Schlüssel schützt Franko mit \
                        dieser Passphrase und fragt sie bei Bedarf ab:"),
                    scale.meta,
                    p.text_secondary,
                ),
                text_input(tr("Passphrase"), page.own_passphrase.as_str())
                    .id("schluessel-passphrase")
                    .secure(true)
                    .on_input(|v| Message::Keys(KeysMsg::OwnPassphrase(v)))
                    .padding([ui.gap(1) + 2.0, ui.gap(2)])
                    .size(scale.list.size)
                    .width(Length::Fixed(320.0))
                    .style(style::input(p, t.radius.medium)),
            ]
                .spacing(ui.gap(1)),
            );
    }
    if let Some((name, _)) = &page.pending {
        col = col.push(
            column![
                ui.text(
                    trf(
                        "{file} enthält einen privaten Schlüssel. Passphrase der Datei:",
                        &[("file", name)]
                    ),
                    scale.list,
                    p.text,
                ),
                row![
                    text_input(tr("Passphrase"), page.file_passphrase.as_str())
                        .id("import-passphrase")
                        .secure(true)
                        .on_input(|v| Message::Keys(KeysMsg::FilePassphrase(v)))
                        .on_submit(msg(KeysMsg::ImportSubmit))
                        .padding([ui.gap(1) + 2.0, ui.gap(2)])
                        .size(scale.list.size)
                        .width(Length::Fixed(320.0))
                        .style(style::input(p, t.radius.medium)),
                    button(ui.text(tr("Importieren"), scale.list, p.on_accent))
                        .padding([ui.gap(1), ui.gap(3)])
                        .on_press_maybe(
                            (!page.file_passphrase.is_empty() && !page.busy)
                                .then(|| msg(KeysMsg::ImportSubmit))
                        )
                        .style(style::primary_button(p, t.radius.medium)),
                    small_button(tr(CANCEL), Some(KeysMsg::ImportCancel)),
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            ]
            .spacing(ui.gap(1)),
        );
    }
    if let Some(note) = &page.note {
        let mut line = row![ui.text(note.as_str(), scale.meta, p.success)]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center);
        if let Some(key) = &page.own.suggest_publish {
            line = line.push(small_button(
                tr(PUBLISH),
                Some(KeysMsg::Own(OwnKeyMsg::Publish(key.clone()))),
            ));
        }
        col = col.push(line);
    }
    if let Some(e) = &page.error {
        col = col.push(ui.text(e.as_str(), scale.meta, p.danger));
    }

    // Schlüssel anderer (ohne Zertifikate von Zertifizierungsstellen).
    col = col.push(section(tr("SCHLÜSSEL ANDERER")));
    let others: Vec<&KeyInfo> = all
        .iter()
        .filter(|k| !k.has_secret && !k.cert.as_ref().is_some_and(|c| c.ca))
        .filter(|k| !crypto.is_offered_only(&k.key))
        .collect();
    if others.is_empty() {
        col = col.push(ui.text(
            tr(
                "Noch keine. Schlüssel kommen mit Mails (siehe unten), aus dem Web Key Directory \
                beim Verfassen oder durch Importieren.",
            ),
            scale.list,
            p.text_secondary,
        ));
    }
    for key in others {
        col = col.push(key_card(
            ui,
            key,
            &tofu,
            page,
            now,
            false,
            badge(key.key.method).into(),
            &small_button,
            None,
        ));
    }

    // Angebotene Schlüssel (ADR 0023).
    col = col.push(section(tr(OFFERED)));
    let offers = crypto.offers();
    if offers.is_empty() && page.rejected.is_none() {
        col = col.push(ui.text(
            tr("Keine. Hier landen Schlüssel, die andere mit ihren Mails mitschicken."),
            scale.list,
            p.text_secondary,
        ));
    }
    for offer in &offers {
        let info = all.iter().find(|k| k.key.fingerprint == offer.fingerprint);
        col = col.push(offer_card(ui, offer, info, &small_button));
    }
    if let Some((email, fpr)) = &page.rejected {
        col = col.push(
            row![
                ui.text(tr(OFFER_REJECTED), scale.list, p.text_secondary),
                small_button(
                    tr(UNDO),
                    Some(KeysMsg::RestoreOffer(email.clone(), fpr.clone()))
                ),
            ]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
        );
    }
    let choice = move |label: &'static str, value: KeyOffers| {
        controls::option(
            ui,
            tr(label),
            settings.key_offers == value,
            msg(KeysMsg::KeyOffers(value)),
        )
    };
    col = col.push(
        column![
            row![
                ui.text(tr(KEY_OFFERS), scale.list, p.text),
                choice(OFFERS_ASK, KeyOffers::Ask),
                choice(OFFERS_ACCEPT, KeyOffers::Accept),
                choice(OFFERS_NEVER, KeyOffers::Never),
            ]
            .spacing(ui.gap(3))
            .align_y(Alignment::Center),
            ui.text(
                match settings.key_offers {
                    KeyOffers::Ask => tr(
                        "Franko merkt sich mitgeschickte Schlüssel und fragt im Mailkopf. Bis du \
                        einen übernimmst, prüft er nur Signaturen.",
                    ),
                    KeyOffers::Accept => tr(
                        "Der erste Schlüssel einer Adresse gilt sofort. Ein anderer Schlüssel für \
                        eine bekannte Adresse wird nur angeboten.",
                    ),
                    KeyOffers::Never => {
                        tr("Franko übernimmt keine Schlüssel aus Mails und merkt sich keine.")
                    }
                },
                scale.meta,
                p.text_tertiary,
            ),
        ]
        .spacing(ui.gap(1)),
    );

    // Schlüsselverzeichnisse (ADR 0023 §4).
    col = col.push(section(tr(DIRECTORIES)));
    let mut dirs = column![].spacing(ui.gap(1));
    for d in KeyDirectory::ALL {
        let on = settings.uses(d);
        let label: &'a str = match d {
            KeyDirectory::Wkd => tr("Web Key Directory"),
            KeyDirectory::Dane => tr("DNS (DANE)"),
            other => other.name(),
        };
        dirs = dirs.push(
            column![
                controls::check(ui, label, on, msg(KeysMsg::Directory(d, !on))),
                container(ui.text(directory_hint(d), scale.meta, p.text_tertiary))
                    .padding(iced::Padding::ZERO.left(ui.gap(4) + 4.0)),
            ]
            .spacing(2),
        );
    }
    col = col.push(dirs);
    col = col.push(
        column![
            controls::check(
                ui,
                tr(AUTO_LOOKUP),
                settings.auto_lookup,
                msg(KeysMsg::AutoLookup(!settings.auto_lookup)),
            ),
            ui.text(
                tr(
                    "Sucht beim Verfassen Schlüssel für Empfänger ohne Schlüssel und für neue Kontakte. Die Verzeichnisse erfahren dabei die Adresse.",
                ),
                scale.meta,
                p.text_tertiary,
            ),
            controls::check(
                ui,
                tr(REFRESH),
                settings.refresh,
                msg(KeysMsg::Refresh(!settings.refresh)),
            ),
            ui.text(
                tr(
                    "Holt etwa einmal pro Woche neue Ablaufdaten und Widerrufe der Schlüssel anderer – einzeln, zu zufälligen Zeiten.",
                ),
                scale.meta,
                p.text_tertiary,
            ),
        ]
        .spacing(ui.gap(1)),
    );

    // Verschlüsseln.
    col = col.push(section(tr(ENCRYPTING)));
    col = col.push(
        column![
            controls::check(
                ui,
                tr(ENCRYPT_SUBJECT),
                settings.encrypt_subject,
                msg(KeysMsg::EncryptSubject(!settings.encrypt_subject)),
            ),
            ui.text(
                tr(
                    "Verschlüsselte Mails tragen außen nur „[...]“ als Betreff; den echten Betreff \
                    sieht nur, wer die Mail entschlüsseln kann.",
                ),
                scale.meta,
                p.text_tertiary,
            ),
        ]
        .spacing(ui.gap(1)),
    );
    col.into()
}

/// Woher ein fremder OpenPGP-Schlüssel stammt, für Karten und Kontakte.
pub fn source_text(source: KeySource) -> &'static str {
    match source {
        KeySource::Autocrypt => tr("Mit einer Mail mitgeschickt (Autocrypt)"),
        KeySource::Gossip => tr("Von einer Mail an mehrere Empfänger (Gossip)"),
        KeySource::Attachment => tr("Als Anhang mitgeschickt"),
        KeySource::Signature => tr("Aus einer signierten Mail"),
        KeySource::Import => tr("Von dir importiert"),
        KeySource::Own => tr("Eigener Schlüssel"),
        KeySource::Wkd => tr("Web Key Directory"),
        KeySource::Dane => tr("DNS (DANE)"),
        KeySource::KeysOpenpgpOrg => "keys.openpgp.org",
        KeySource::Mailvelope => "keys.mailvelope.com",
        KeySource::Hkp => "keyserver.ubuntu.com",
    }
}

/// Ein angebotener Schlüssel mit **Schlüssel übernehmen** und **Nicht übernehmen**.
fn offer_card<'a, B>(
    ui: Ui<'a>,
    offer: &Offer,
    info: Option<&KeyInfo>,
    small_button: &B,
) -> Element<'a, Message>
where
    B: Fn(&str, Option<KeysMsg>) -> iced::widget::Button<'a, Message>,
{
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let who = info
        .and_then(|k| k.user_ids.first().cloned())
        .unwrap_or_else(|| offer.email.clone());
    let source = source_text(offer.source);
    let mut status = vec![source.to_owned(), date(offer.seen)];
    if let Some(k) = info {
        status.insert(0, k.algorithm.clone());
    }
    let (email, fpr) = (offer.email.clone(), offer.fingerprint.clone());
    container(
        column![
            row![
                ui.icon(Icon::Key, t.size.icon_regular, p.text_secondary),
                ui.text(who, scale.list_unread, p.text),
            ]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
            ui.text(
                franko_crypto::grouped_fingerprint(&offer.fingerprint),
                scale.meta,
                p.text_secondary
            )
            .font(iced::Font::MONOSPACE),
            ui.text(status.join(" · "), scale.meta, p.text_tertiary),
            row![
                small_button(
                    tr(OFFER_ACCEPT),
                    Some(KeysMsg::AcceptOffer(email.clone(), fpr.clone()))
                ),
                small_button(tr(OFFER_REJECT), Some(KeysMsg::RejectOffer(email, fpr))),
            ]
            .spacing(ui.gap(1)),
        ]
        .spacing(ui.gap(1)),
    )
    .padding([ui.gap(2), ui.gap(3)])
    .width(Length::Fill)
    .style(style::card(p.background, p.border, t.radius.medium))
    .into()
}

#[allow(clippy::too_many_arguments)]
fn key_card<'a, B>(
    ui: Ui<'a>,
    key: &KeyInfo,
    tofu: &[TofuRecord],
    page: &'a KeysPage,
    now: i64,
    own: bool,
    badge: Element<'a, Message>,
    small_button: &B,
    extra: Option<Element<'a, Message>>,
) -> Element<'a, Message>
where
    B: Fn(&str, Option<KeysMsg>) -> iced::widget::Button<'a, Message>,
{
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let msg = Message::Keys;
    let who = key
        .user_ids
        .first()
        .cloned()
        .or_else(|| key.emails.first().cloned())
        .unwrap_or_else(|| tr("Ohne Namen").to_owned());
    let (valid, warn) = validity(key, now);
    let is_verified = verified(key, tofu);
    let mut status = vec![key.algorithm.clone(), valid];
    if !own {
        status.push(match (key.key.method, is_verified) {
            (Method::OpenPgp, true) => tr("Fingerabdruck überprüft").to_owned(),
            (Method::OpenPgp, false) => tr("Vertrauen beim ersten Kontakt").to_owned(),
            (Method::Smime, true) => tr("Zertifikat vertraut").to_owned(),
            (Method::Smime, false) => {
                tr("Geprüft über die Zertifizierungsstellen des Systems").to_owned()
            }
        });
    }
    let mut col = column![
        row![
            ui.icon(
                if own { Icon::KeyRound } else { Icon::Key },
                t.size.icon_regular,
                p.text_secondary
            ),
            ui.text(who, scale.list_unread, p.text),
            badge,
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center),
        ui.text(key.key.to_string(), scale.meta, p.text_secondary)
            .font(iced::Font::MONOSPACE),
        ui.text(
            status.join(" · "),
            scale.meta,
            if warn {
                p.warning_text
            } else {
                p.text_tertiary
            }
        ),
    ]
    .spacing(ui.gap(1));
    if let Some(cert) = &key.cert {
        col = col.push(ui.text(
            trf("Aussteller: {issuer}", &[("issuer", &cert.issuer)]),
            scale.meta,
            p.text_tertiary,
        ));
    }
    let k = key.key.clone();
    let mut actions = row![].spacing(ui.gap(1)).align_y(Alignment::Center);
    let export_label = match key.key.method {
        Method::OpenPgp => tr(EXPORT_PUBLIC),
        Method::Smime => tr(EXPORT_CERT),
    };
    actions = actions.push(small_button(
        export_label,
        Some(KeysMsg::ExportPublic(k.clone())),
    ));
    if own {
        actions = actions.push(small_button(
            tr(ATTACH),
            Some(KeysMsg::AttachToMail(k.clone())),
        ));
        if key.key.method == Method::OpenPgp {
            actions = actions.push(small_button(
                tr(EXPORT_PRIVATE),
                Some(KeysMsg::ExportPrivate(k.clone())),
            ));
        }
    } else {
        let (label, on) = match (key.key.method, is_verified) {
            (Method::OpenPgp, false) => (MARK_VERIFIED, true),
            (Method::OpenPgp, true) => (UNMARK_VERIFIED, false),
            (Method::Smime, false) => (TRUST, true),
            (Method::Smime, true) => (UNTRUST, false),
        };
        actions = actions.push(small_button(tr(label), Some(KeysMsg::Trust(k.clone(), on))));
    }
    actions = actions.push(Space::new().width(Length::Fill));
    actions = actions.push(
        button(ui.text(tr(DELETE), scale.meta, p.danger))
            .padding([ui.gap(0) + 2.0, ui.gap(2)])
            .on_press(msg(KeysMsg::Delete(k.clone())))
            .style(style::flat_button(p, t.radius.small)),
    );
    col = col.push(actions);
    if let Some(extra) = extra {
        col = col.push(extra);
    }

    if page.export.as_ref().is_some_and(|(e, _)| *e == key.key)
        && let Some((_, pass)) = &page.export
    {
        col = col.push(
            column![
                ui.text(
                    tr("Passphrase für die Sicherung – du brauchst sie beim Einspielen:"),
                    scale.meta,
                    p.text_secondary
                ),
                row![
                    text_input(tr("Passphrase"), pass.as_str())
                        .id("export-passphrase")
                        .secure(true)
                        .on_input(|v| Message::Keys(KeysMsg::ExportPassphrase(v)))
                        .on_submit(msg(KeysMsg::ExportPrivateSubmit))
                        .padding([ui.gap(1) + 2.0, ui.gap(2)])
                        .size(scale.list.size)
                        .width(Length::Fixed(300.0))
                        .style(style::input(p, t.radius.medium)),
                    button(ui.text(tr("Exportieren"), scale.list, p.on_accent))
                        .padding([ui.gap(1), ui.gap(3)])
                        .on_press_maybe(
                            (!pass.is_empty()).then(|| msg(KeysMsg::ExportPrivateSubmit))
                        )
                        .style(style::primary_button(p, t.radius.medium)),
                    small_button(tr(CANCEL), Some(KeysMsg::ExportCancel)),
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            ]
            .spacing(ui.gap(1)),
        );
    }
    if page.confirm_delete.as_ref() == Some(&key.key) {
        let warning = if own {
            tr(
                "Ohne diesen privaten Schlüssel kannst du an dich verschlüsselte Mails nicht mehr \
                lesen. Das lässt sich nicht rückgängig machen.",
            )
        } else {
            tr("Der Schlüssel wird aus Franko entfernt. Das lässt sich nicht rückgängig machen.")
        };
        col = col.push(
            container(
                row![
                    ui.text(warning, scale.meta, p.text).width(Length::Fill),
                    button(ui.text(tr(DELETE_CONFIRM), scale.meta, p.on_accent))
                        .padding([ui.gap(0) + 2.0, ui.gap(2)])
                        .on_press(msg(KeysMsg::DeleteConfirm))
                        .style(style::danger_button(p, t.radius.small)),
                    small_button(tr(CANCEL), Some(KeysMsg::DeleteCancel)),
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            )
            .padding([ui.gap(1), ui.gap(2)])
            .style(style::card(p.warning_background, p.warning, t.radius.small)),
        );
    }
    container(col)
        .padding([ui.gap(2), ui.gap(3)])
        .width(Length::Fill)
        .style(style::card(p.background, p.border, t.radius.medium))
        .into()
}

/// Pflege eines eigenen OpenPGP-Schlüssels (M17 Teil C): Stand der Veröffentlichung, Hinweis
/// vor dem Ablauf, fehlende Adressen, Knöpfe und die Panels dazu.
fn own_pgp<'a, B>(
    ui: Ui<'a>,
    key: &KeyInfo,
    page: &'a KeysPage,
    crypto: &Crypto,
    missing: Vec<(String, String)>,
    now: i64,
    small_button: &B,
) -> Element<'a, Message>
where
    B: Fn(&str, Option<KeysMsg>) -> iced::widget::Button<'a, Message>,
{
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let msg = |m: OwnKeyMsg| Message::Keys(KeysMsg::Own(m));
    let own = |m: OwnKeyMsg| Some(KeysMsg::Own(m));
    let state = &page.own;
    let k = key.key.clone();
    let busy = state.busy.as_ref() == Some(&key.key);
    let mut col = column![].spacing(ui.gap(1));

    // Wo der Schlüssel steht.
    let pubs = crypto.publications(&key.key);
    if pubs.is_empty() {
        col = col.push(ui.text(
            tr("Noch nicht veröffentlicht."),
            scale.meta,
            p.text_tertiary,
        ));
    }
    for target in PublishTarget::ALL {
        let entries: Vec<String> = pubs
            .iter()
            .filter(|x| x.target == target)
            .map(|x| {
                let what = match x.state {
                    PublishState::Published => tr("veröffentlicht"),
                    PublishState::Pending => tr("Bestätigung ausstehend"),
                };
                if x.email.is_empty() {
                    what.to_owned()
                } else {
                    format!("{}: {what}", x.email)
                }
            })
            .collect();
        if !entries.is_empty() {
            col = col.push(ui.text(
                format!("{} · {}", target_name(target), entries.join(" · ")),
                scale.meta,
                p.text_secondary,
            ));
        }
    }

    // Hinweis vor dem Ablauf.
    if !key.revoked
        && let Some(e) = key.expires
        && (key.expired_at(now) || key.expires_soon_at(now))
    {
        let text = if key.expired_at(now) {
            trf(
                "Dein Schlüssel ist am {date} abgelaufen. Verlängere ihn, um ihn weiter zu nutzen.",
                &[("date", &date(e))],
            )
        } else {
            trf(
                "Dein Schlüssel läuft am {date} ab. Verlängere ihn, damit andere dir weiter \
                verschlüsselt schreiben können.",
                &[("date", &date(e))],
            )
        };
        col = col.push(
            container(
                row![
                    ui.icon(Icon::Clock, t.size.icon_regular, p.warning_text),
                    ui.text(text, scale.meta, p.text).width(Length::Fill),
                    small_button(tr(EXTEND), own(OwnKeyMsg::Extend(k.clone()))),
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            )
            .padding([ui.gap(1), ui.gap(2)])
            .style(style::card(p.warning_background, p.warning, t.radius.small)),
        );
    }

    // Adressen der Identitäten, die im Schlüssel fehlen.
    for (name, address) in missing {
        let text = trf("Im Schlüssel fehlt {address}.", &[("address", &address)]);
        col = col.push(
            row![
                ui.text(text, scale.meta, p.text_secondary)
                    .width(Length::Fill),
                small_button(
                    tr(ADD_ADDRESS),
                    (!busy).then(|| KeysMsg::Own(OwnKeyMsg::AddAddress(k.clone(), name, address))),
                ),
            ]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
        );
    }

    // Knöpfe; bricht um, wenn die Karte schmal ist (deutsche Beschriftungen sind lang).
    let enabled = |m: OwnKeyMsg| (!busy).then_some(KeysMsg::Own(m));
    let mut actions = row![small_button(
        tr(PUBLISH),
        enabled(OwnKeyMsg::Publish(k.clone()))
    )]
    .spacing(ui.gap(1))
    .align_y(Alignment::Center);
    if !key.revoked {
        actions = actions
            .push(small_button(
                tr(EXTEND),
                enabled(OwnKeyMsg::Extend(k.clone())),
            ))
            .push(small_button(
                tr(TRANSFER),
                enabled(OwnKeyMsg::Transfer(k.clone())),
            ));
    }
    actions = actions.push(small_button(
        tr(EXPORT_WKD),
        enabled(OwnKeyMsg::ExportWkd(k.clone())),
    ));
    if !key.revoked {
        actions = actions.push(
            button(ui.text(tr(REVOKE), scale.meta, p.danger))
                .padding([ui.gap(0) + 2.0, ui.gap(2)])
                .on_press_maybe((!busy).then(|| msg(OwnKeyMsg::Revoke(k.clone()))))
                .style(style::flat_button(p, t.radius.small)),
        );
    }
    if busy {
        actions = actions.push(ui.text(tr("Bitte warten …"), scale.meta, p.text_secondary));
    }
    let actions = actions.wrap().vertical_spacing(ui.gap(1));
    col = col.push(actions);

    // Panel **Veröffentlichen …**
    if let Some(panel) = state.publish.as_ref().filter(|x| x.key == key.key) {
        let mut targets = column![ui.text(
            tr("Wo soll dein öffentlicher Schlüssel stehen?"),
            scale.meta,
            p.text_secondary
        )]
        .spacing(ui.gap(1));
        for target in PublishTarget::ALL {
            let on = panel.targets.contains(&target);
            let available = target != PublishTarget::Wks || panel.wks == Some(true);
            let check: Element<'a, Message> = if available {
                controls::check(
                    ui,
                    target_name(target),
                    on,
                    msg(OwnKeyMsg::Target(target, !on)),
                )
            } else {
                controls::check_disabled(ui, target_name(target))
            };
            let hint = match (target, panel.wks) {
                (PublishTarget::Wks, None) => tr("Wird geprüft …"),
                (PublishTarget::Wks, Some(false)) => {
                    tr("Dein Anbieter bietet keinen Web Key Service an.")
                }
                _ => target_hint(target),
            };
            let hint_color = if target == PublishTarget::Hkp {
                p.warning_text
            } else {
                p.text_tertiary
            };
            targets = targets.push(
                column![
                    check,
                    container(ui.text(hint, scale.meta, hint_color))
                        .padding(iced::Padding::ZERO.left(ui.gap(4) + 4.0)),
                ]
                .spacing(2),
            );
        }
        targets = targets.push(
            row![
                button(ui.text(tr(PUBLISH_NOW), scale.meta, p.on_accent))
                    .padding([ui.gap(0) + 2.0, ui.gap(2)])
                    .on_press_maybe(
                        (!panel.targets.is_empty() && !busy).then(|| msg(OwnKeyMsg::PublishSubmit))
                    )
                    .style(style::primary_button(p, t.radius.small)),
                small_button(tr(CANCEL), own(OwnKeyMsg::PublishCancel)),
            ]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
        );
        col = col.push(
            container(targets)
                .padding([ui.gap(1), ui.gap(2)])
                .width(Length::Fill)
                .style(style::card(p.sidebar, p.border_soft, t.radius.small)),
        );
    }

    // Panel **Gültigkeit verlängern …**
    if state.extend.as_ref() == Some(&key.key) {
        col = col.push(
            container(
                row![
                    ui.text(
                        tr("Wie lange soll der Schlüssel ab heute gelten?"),
                        scale.meta,
                        p.text
                    )
                    .width(Length::Fill),
                    small_button(tr("1 Jahr"), own(OwnKeyMsg::ExtendBy(1))),
                    small_button(tr("2 Jahre"), own(OwnKeyMsg::ExtendBy(2))),
                    small_button(tr("3 Jahre"), own(OwnKeyMsg::ExtendBy(3))),
                    small_button(tr(CANCEL), own(OwnKeyMsg::ExtendCancel)),
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            )
            .padding([ui.gap(1), ui.gap(2)])
            .width(Length::Fill)
            .style(style::card(p.sidebar, p.border_soft, t.radius.small)),
        );
    }

    // Panel **Widerrufen …** (unumkehrbar: Bestätigung in der Karte).
    if let Some((_, reason)) = state.revoke.as_ref().filter(|(r, _)| *r == key.key) {
        let mut reasons = row![ui.text(tr("Grund:"), scale.meta, p.text)]
            .spacing(ui.gap(3))
            .align_y(Alignment::Center);
        for r in [
            RevocationReason::Compromised,
            RevocationReason::Superseded,
            RevocationReason::Retired,
        ] {
            reasons = reasons.push(controls::option(
                ui,
                reason_name(r),
                *reason == Some(r),
                msg(OwnKeyMsg::RevokeReason(r)),
            ));
        }
        col = col.push(
            container(
                column![
                    ui.text(
                        tr(
                            "Ein widerrufener Schlüssel signiert nicht mehr und wird nicht mehr \
                            mitgeschickt. Franko veröffentlicht den Widerruf überall, wo der \
                            Schlüssel steht. Das lässt sich nicht rückgängig machen."
                        ),
                        scale.meta,
                        p.text
                    ),
                    reasons,
                    row![
                        button(ui.text(tr(REVOKE_CONFIRM), scale.meta, p.on_accent))
                            .padding([ui.gap(0) + 2.0, ui.gap(2)])
                            .on_press_maybe(reason.map(|_| msg(OwnKeyMsg::RevokeConfirm)))
                            .style(style::danger_button(p, t.radius.small)),
                        small_button(tr(CANCEL), own(OwnKeyMsg::RevokeCancel)),
                    ]
                    .spacing(ui.gap(2))
                    .align_y(Alignment::Center),
                ]
                .spacing(ui.gap(1)),
            )
            .padding([ui.gap(1), ui.gap(2)])
            .width(Length::Fill)
            .style(style::card(p.warning_background, p.warning, t.radius.small)),
        );
    }

    // Nach **Auf anderes Gerät übertragen …**: der Setup-Code, nur jetzt.
    if let Some((_, code)) = state.setup_code.as_ref().filter(|(r, _)| *r == key.key) {
        let groups: Vec<&str> = code.expose().split('-').collect();
        let lines: Vec<String> = groups.chunks(3).map(|c| c.join(" - ")).collect();
        col =
            col.push(
                container(
                    column![
                    ui.text(tr("Setup-Code – nur jetzt sichtbar:"), scale.meta, p.text),
                    ui.text(lines.join("\n"), scale.list, p.text)
                        .font(iced::Font::MONOSPACE),
                    ui.text(
                        tr("Die Setup Message liegt gleich in deinem Posteingang. Öffne sie auf \
                            dem anderen Gerät und gib dort diesen Code ein."),
                        scale.meta,
                        p.text_secondary
                    ),
                    small_button(tr(DONE), own(OwnKeyMsg::TransferDone)),
                ]
                    .spacing(ui.gap(1)),
                )
                .padding([ui.gap(1), ui.gap(2)])
                .width(Length::Fill)
                .style(style::card(p.sidebar, p.border_soft, t.radius.small)),
            );
    }
    col.into()
}
