//! Eigene OpenPGP-Schlüssel pflegen und veröffentlichen (M17 Teil C, ADR 0023 §5, §6).
//!
//! Auf der Karte des eigenen Schlüssels: **Veröffentlichen …**, **Gültigkeit verlängern …**,
//! **Adresse hinzufügen**, **Widerrufen …**, **Auf anderes Gerät übertragen …** und
//! **WKD-Dateien exportieren**. In der Leseansicht: **Adresse bestätigen**,
//! **Veröffentlichung bestätigen** und **Schlüssel einrichten**.
//!
//! Netz und Rechnen laufen im Hintergrund. Mails an den Web Key Service gehen über den
//! Postausgang der Identität (SMTP), die Setup Message per IMAP in deren Posteingang.

use std::path::PathBuf;

use franko_core::account::AccountId;
use franko_core::i18n::{Lang, tr, trf};
use franko_core::secret::Secret;
use franko_crypto::wks::WksRequest;
use franko_crypto::{KeyInfo, KeyRef, Method, PublishTarget, RevocationReason};
use franko_store::{NewOutgoing, Store};
use iced::Task;

use super::{Franko, Message, OutboxMsg, Pane, ReaderMsg};
use crate::crypto::{KeyMail, PublishReport, target_name};
use crate::sync as engines;

/// Panel **Veröffentlichen …** auf der Karte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishPanel {
    pub key: KeyRef,
    pub targets: Vec<PublishTarget>,
    /// Bietet der Anbieter einen Web Key Service an? `None`: wird noch geprüft.
    pub wks: Option<bool>,
}

/// Zustand der Pflege eigener Schlüssel auf der Seite **Schlüssel & Zertifikate**.
#[derive(Debug, Default)]
pub struct OwnKeyState {
    pub publish: Option<PublishPanel>,
    /// **Gültigkeit verlängern …** offen.
    pub extend: Option<KeyRef>,
    /// **Widerrufen …** offen: Schlüssel und gewählter Grund.
    pub revoke: Option<(KeyRef, Option<RevocationReason>)>,
    /// Nach **Auf anderes Gerät übertragen …**: der Setup-Code, nur bis **Fertig**.
    pub setup_code: Option<(KeyRef, Secret)>,
    /// Läuft gerade etwas für diesen Schlüssel?
    pub busy: Option<KeyRef>,
    /// Gerade erzeugt: **Veröffentlichen …** neben dem Hinweis anbieten.
    pub suggest_publish: Option<KeyRef>,
}

#[derive(Debug, Clone)]
pub enum OwnKeyMsg {
    Publish(KeyRef),
    WksChecked(KeyRef, bool),
    Target(PublishTarget, bool),
    PublishSubmit,
    PublishCancel,
    /// Fertig hochgeladen; `auto`: nach Verlängern, neuer Adresse oder Widerruf.
    Published(KeyRef, Box<PublishReport>, bool),
    WksQueued(KeyRef, Result<Vec<AccountId>, String>),
    Extend(KeyRef),
    ExtendBy(u32),
    ExtendCancel,
    AddAddress(KeyRef, String, String),
    Revoke(KeyRef),
    RevokeReason(RevocationReason),
    RevokeConfirm,
    RevokeCancel,
    /// Verlängert, Adresse hinzugefügt bzw. widerrufen (Hinweis); danach automatisch neu
    /// veröffentlichen.
    Changed(KeyRef, Result<KeyInfo, String>, &'static str),
    Transfer(KeyRef),
    Transferred(Result<(KeyRef, Secret, AccountId), String>),
    TransferDone,
    ExportWkd(KeyRef),
    WkdExported(Result<PathBuf, String>),
}

/// Aktionen der Leisten in der Leseansicht.
#[derive(Debug, Clone)]
pub enum KeyMailMsg {
    ConfirmAddress(PublishTarget, KeyRef, String, String),
    ConfirmWks(KeyRef, WksRequest),
    SetupCode(String),
    SetupPassphrase(String),
    Setup(String),
    /// Erledigt: Hinweis bzw. Fehler, Konto für den Versand.
    Done(Result<(String, Option<AccountId>), String>),
}

/// Sprache für die Bestätigungsmails von keys.openpgp.org.
fn locale() -> &'static str {
    match franko_core::i18n::current() {
        Lang::De => "de_DE",
        Lang::En => "en_US",
    }
}

const SETUP_CODE_HINT: &str = "Setup-Code";

/// Konto mit einer Identität für `address`.
fn account_for(settings: &franko_core::settings::Settings, address: &str) -> Option<AccountId> {
    let address = address.trim().to_ascii_lowercase();
    settings
        .accounts
        .iter()
        .find(|a| {
            a.identities
                .iter()
                .any(|i| i.address.trim().eq_ignore_ascii_case(&address))
        })
        .map(|a| a.id.clone())
}

/// Legt eine Mail von Franko in den Postausgang von `account`. Blockierend.
fn queue_mail(
    store: &Store,
    account: &AccountId,
    sender: &str,
    recipient: &str,
    raw: &[u8],
    subject: &str,
) -> Result<(), String> {
    let now = jiff::Timestamp::now().as_second();
    store
        .outbox_add(&NewOutgoing {
            account: Some(account),
            draft: None,
            sender,
            recipients: &[recipient.to_owned()],
            raw,
            copy: None,
            after: &[],
            subject,
            recipients_text: recipient,
            now,
            not_before: now,
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

impl Franko {
    /// Schaltflächen und Panels eigener Schlüssel.
    pub(super) fn own_key_update(&mut self, m: OwnKeyMsg) -> Task<Message> {
        let Some(crypto) = self.crypto.clone() else {
            return Task::none();
        };
        let secrets = self.secrets.clone();
        match m {
            OwnKeyMsg::Publish(key) => {
                self.keys.own.suggest_publish = None;
                let emails = crypto
                    .openpgp_key(&key.fingerprint)
                    .map(|k| k.emails)
                    .unwrap_or_default();
                self.keys.own.publish = Some(PublishPanel {
                    key: key.clone(),
                    targets: PublishTarget::ALL
                        .into_iter()
                        .filter(|t| t.default_on())
                        .collect(),
                    wks: None,
                });
                self.keys.error = None;
                self.keys.note = None;
                Task::perform(
                    async move { crypto.wks_available(emails).await },
                    move |ok| {
                        Message::Keys(super::keys::KeysMsg::Own(OwnKeyMsg::WksChecked(key, ok)))
                    },
                )
            }
            OwnKeyMsg::WksChecked(key, ok) => {
                if let Some(p) = self.keys.own.publish.as_mut()
                    && p.key == key
                {
                    p.wks = Some(ok);
                    if !ok {
                        p.targets.retain(|t| *t != PublishTarget::Wks);
                    }
                }
                Task::none()
            }
            OwnKeyMsg::Target(target, on) => {
                if let Some(p) = self.keys.own.publish.as_mut() {
                    p.targets.retain(|t| *t != target);
                    if on && (target != PublishTarget::Wks || p.wks == Some(true)) {
                        p.targets.push(target);
                        p.targets.sort();
                    }
                }
                Task::none()
            }
            OwnKeyMsg::PublishCancel => {
                self.keys.own.publish = None;
                Task::none()
            }
            OwnKeyMsg::PublishSubmit => {
                let Some(panel) = self.keys.own.publish.take() else {
                    return Task::none();
                };
                if panel.targets.is_empty() {
                    return Task::none();
                }
                self.publish_key(panel.key, panel.targets, false)
            }
            OwnKeyMsg::Published(key, report, auto) => self.published(key, *report, auto),
            OwnKeyMsg::WksQueued(key, result) => {
                if self.keys.own.busy.as_ref() == Some(&key) {
                    self.keys.own.busy = None;
                }
                match result {
                    Ok(accounts) => {
                        let mut tasks: Vec<Task<Message>> = accounts
                            .into_iter()
                            .map(|a| Task::done(Message::QueueChanged(a)))
                            .collect();
                        tasks.push(Task::done(Message::Outbox(OutboxMsg::Kick)));
                        Task::batch(tasks)
                    }
                    Err(e) => {
                        self.keys.error = Some(e);
                        Task::none()
                    }
                }
            }
            OwnKeyMsg::Extend(key) => {
                self.keys.own.extend = Some(key);
                self.keys.own.revoke = None;
                Task::none()
            }
            OwnKeyMsg::ExtendCancel => {
                self.keys.own.extend = None;
                Task::none()
            }
            OwnKeyMsg::ExtendBy(years) => {
                let Some(key) = self.keys.own.extend.take() else {
                    return Task::none();
                };
                let own = match self.own_passphrase() {
                    Ok(o) => o,
                    Err(e) => {
                        self.keys.error = Some(e);
                        return Task::none();
                    }
                };
                self.keys.own.busy = Some(key.clone());
                Task::perform(
                    engines::blocking(move || {
                        Ok(crypto.extend(&key, years, own.as_ref(), secrets.as_deref()))
                            .map(|r| (key, r))
                    }),
                    |r: Result<_, String>| match r {
                        Ok((key, r)) => own_msg(OwnKeyMsg::Changed(key, r, EXTENDED)),
                        Err(e) => Message::Keys(super::keys::KeysMsg::Changed(Err(e))),
                    },
                )
            }
            OwnKeyMsg::AddAddress(key, name, email) => {
                let own = match self.own_passphrase() {
                    Ok(o) => o,
                    Err(e) => {
                        self.keys.error = Some(e);
                        return Task::none();
                    }
                };
                self.keys.own.busy = Some(key.clone());
                Task::perform(
                    engines::blocking(move || {
                        Ok((
                            key.clone(),
                            crypto.add_address(
                                &key,
                                &name,
                                &email,
                                own.as_ref(),
                                secrets.as_deref(),
                            ),
                        ))
                    }),
                    |r: Result<_, String>| match r {
                        Ok((key, r)) => own_msg(OwnKeyMsg::Changed(key, r, ADDED)),
                        Err(e) => Message::Keys(super::keys::KeysMsg::Changed(Err(e))),
                    },
                )
            }
            OwnKeyMsg::Revoke(key) => {
                self.keys.own.revoke = Some((key, None));
                self.keys.own.extend = None;
                Task::none()
            }
            OwnKeyMsg::RevokeReason(reason) => {
                if let Some((_, r)) = self.keys.own.revoke.as_mut() {
                    *r = Some(reason);
                }
                Task::none()
            }
            OwnKeyMsg::RevokeCancel => {
                self.keys.own.revoke = None;
                Task::none()
            }
            OwnKeyMsg::RevokeConfirm => {
                // Ohne Grund bleibt die Rückfrage offen.
                let Some((key, Some(reason))) = self.keys.own.revoke.clone() else {
                    return Task::none();
                };
                self.keys.own.revoke = None;
                // Ohne eingegebene Passphrase und ohne Schlüsselbund hilft das abgelegte
                // Widerrufszertifikat.
                let own = self.own_passphrase().ok().flatten();
                self.keys.own.busy = Some(key.clone());
                Task::perform(
                    engines::blocking(move || {
                        Ok((
                            key.clone(),
                            crypto.revoke(&key, reason, own.as_ref(), secrets.as_deref()),
                        ))
                    }),
                    |r: Result<_, String>| match r {
                        Ok((key, r)) => own_msg(OwnKeyMsg::Changed(key, r, REVOKED)),
                        Err(e) => Message::Keys(super::keys::KeysMsg::Changed(Err(e))),
                    },
                )
            }
            OwnKeyMsg::Changed(key, result, note) => {
                if self.keys.own.busy.as_ref() == Some(&key) {
                    self.keys.own.busy = None;
                }
                match result {
                    Ok(_) => {
                        self.keys.error = None;
                        self.keys.note = Some(tr(note).to_owned());
                        self.contacts_sync_keys();
                        // Wo der Schlüssel schon liegt, kommt der neue Stand hin (neue
                        // Adressen brauchen dort wieder eine Bestätigung).
                        let targets = crypto.publication_targets(&key);
                        if targets.is_empty() {
                            Task::none()
                        } else {
                            self.publish_key(key, targets, true)
                        }
                    }
                    Err(e) => {
                        self.keys.error = Some(e);
                        Task::none()
                    }
                }
            }
            OwnKeyMsg::Transfer(key) => {
                let Some(address) = crypto.openpgp_key(&key.fingerprint).and_then(|k| {
                    k.emails
                        .into_iter()
                        .find(|e| account_for(&self.settings, e).is_some())
                }) else {
                    self.keys.error = Some(tr(NO_IDENTITY).to_owned());
                    return Task::none();
                };
                let Some(account) = account_for(&self.settings, &address) else {
                    return Task::none();
                };
                let Some(store) = self.store.clone() else {
                    return Task::none();
                };
                let own = match self.own_passphrase() {
                    Ok(o) => o,
                    Err(e) => {
                        self.keys.error = Some(e);
                        return Task::none();
                    }
                };
                // Autocrypt 4.4.2: die Einstellung der Identität reist mit.
                let prefer = self
                    .settings
                    .accounts
                    .iter()
                    .flat_map(|a| a.identities.iter())
                    .any(|i| i.prefer_encrypt && i.address.trim().eq_ignore_ascii_case(&address));
                self.keys.own.busy = Some(key.clone());
                self.keys.error = None;
                Task::perform(
                    engines::blocking(move || {
                        let (code, mail) = crypto.transfer(
                            &key,
                            &address,
                            prefer,
                            own.as_ref(),
                            secrets.as_deref(),
                        )?;
                        let now = jiff::Timestamp::now().as_second();
                        store
                            .queue_append(&account, "INBOX", &mail, &[], now)
                            .map_err(|e| e.to_string())?;
                        Ok((key, code, account))
                    }),
                    |r| own_msg(OwnKeyMsg::Transferred(r)),
                )
            }
            OwnKeyMsg::Transferred(result) => {
                self.keys.own.busy = None;
                match result {
                    Ok((key, code, account)) => {
                        self.keys.own.setup_code = Some((key, code));
                        self.keys.note = None;
                        Task::done(Message::QueueChanged(account))
                    }
                    Err(e) => {
                        self.keys.error = Some(e);
                        Task::none()
                    }
                }
            }
            OwnKeyMsg::TransferDone => {
                self.keys.own.setup_code = None;
                Task::none()
            }
            OwnKeyMsg::ExportWkd(key) => Task::perform(
                async move {
                    let Some(folder) = rfd::AsyncFileDialog::new().pick_folder().await else {
                        return Err(String::new());
                    };
                    let dir = folder.path().to_path_buf();
                    engines::blocking(move || {
                        let files = crypto.wkd_files(&key)?;
                        write_wkd(&dir, &files)?;
                        Ok(dir)
                    })
                    .await
                },
                |r| own_msg(OwnKeyMsg::WkdExported(r)),
            ),
            OwnKeyMsg::WkdExported(result) => {
                match result {
                    Ok(dir) => {
                        self.keys.note = Some(trf(
                            "WKD-Dateien gespeichert in {path}. Lege den Inhalt des passenden \
                            Ordners ins Wurzelverzeichnis der Website.",
                            &[("path", &dir.display().to_string())],
                        ))
                    }
                    Err(e) if e.is_empty() => {}
                    Err(e) => self.keys.error = Some(e),
                }
                Task::none()
            }
        }
    }

    /// Lädt den Schlüssel bei `targets` hoch (Netz, im Hintergrund).
    fn publish_key(
        &mut self,
        key: KeyRef,
        targets: Vec<PublishTarget>,
        auto: bool,
    ) -> Task<Message> {
        let Some(crypto) = self.crypto.clone() else {
            return Task::none();
        };
        self.keys.own.busy = Some(key.clone());
        let locale = locale();
        Task::perform(
            async move {
                let report = crypto.publish(key.clone(), targets, locale).await;
                (key, report)
            },
            move |(key, report)| own_msg(OwnKeyMsg::Published(key, Box::new(report), auto)),
        )
    }

    /// Ergebnis von **Veröffentlichen**: Hinweise, Fehler; Einreichungen beim Web Key Service in
    /// den Postausgang.
    fn published(&mut self, key: KeyRef, report: PublishReport, auto: bool) -> Task<Message> {
        if self.keys.own.busy.as_ref() == Some(&key) {
            self.keys.own.busy = None;
        }
        let mut notes = Vec::new();
        if auto {
            // Hinweis zur Änderung (verlängert, widerrufen …) bleibt vorn.
            notes.extend(self.keys.note.take());
            notes.push(tr("Veröffentlichung aktualisiert.").to_owned());
        }
        if !report.pending.is_empty() {
            notes.push(trf(
                "Bestätigungsmail an {addresses} unterwegs – öffne sie in Franko und klicke auf \
                „Adresse bestätigen“.",
                &[("addresses", &report.pending.join(", "))],
            ));
        }
        if !report.no_wks.is_empty() && report.wks_mails.is_empty() {
            notes.push(tr("Dein Anbieter bietet keinen Web Key Service an.").to_owned());
        }
        let errors: Vec<String> = report
            .errors
            .iter()
            .map(|(t, e)| format!("{}: {e}", target_name(*t)))
            .collect();
        self.keys.error = (!errors.is_empty()).then(|| errors.join(" · "));
        let mut tasks = Vec::new();
        if !report.wks_mails.is_empty() {
            notes.push(
                tr(
                    "Anfrage an den Web Key Service gesendet. Dein Anbieter schickt dir eine \
                Bestätigungsanfrage.",
                )
                .to_owned(),
            );
            let jobs: Vec<(AccountId, String, String, Vec<u8>)> = report
                .wks_mails
                .into_iter()
                .filter_map(|(email, submission, mail)| {
                    Some((
                        account_for(&self.settings, &email)?,
                        email,
                        submission,
                        mail,
                    ))
                })
                .collect();
            if let (Some(store), Some(crypto)) = (self.store.clone(), self.crypto.clone()) {
                let key2 = key.clone();
                tasks.push(Task::perform(
                    engines::blocking(move || {
                        let mut accounts = Vec::new();
                        for (account, email, submission, mail) in jobs {
                            queue_mail(
                                &store,
                                &account,
                                &email,
                                &submission,
                                &mail,
                                "Key publishing request",
                            )?;
                            crypto.wks_submitted(&key2, &email, &submission)?;
                            if !accounts.contains(&account) {
                                accounts.push(account);
                            }
                        }
                        Ok(accounts)
                    }),
                    move |r| own_msg(OwnKeyMsg::WksQueued(key, r)),
                ));
            }
        }
        self.keys.note = (!notes.is_empty()).then(|| notes.join(" "));
        Task::batch(tasks)
    }

    /// Leisten der Leseansicht zu eigenen Schlüsseln.
    pub(super) fn key_mail_update(&mut self, pane: Pane, m: KeyMailMsg) -> Task<Message> {
        let Some(crypto) = self.crypto.clone() else {
            return Task::none();
        };
        let secrets = self.secrets.clone();
        let has_keyring = self.has_keyring();
        let store = self.store.clone();
        let reply_account = |address: &str| account_for(&self.settings, address);
        let wks_account = match &m {
            KeyMailMsg::ConfirmWks(_, req) => reply_account(&req.address),
            _ => None,
        };
        let Some(r) = self.reader_mut(pane) else {
            return Task::none();
        };
        let done = move |r| Message::Reader(pane, ReaderMsg::KeyMail(KeyMailMsg::Done(r)));
        match m {
            KeyMailMsg::ConfirmAddress(target, key, email, link) => {
                r.seal.key_error = None;
                let open = Task::done(Message::OpenLink(link));
                let mark = Task::perform(
                    engines::blocking(move || {
                        crypto.confirm_publication(target, &key, &email)?;
                        Ok((
                            trf(
                                "Bestätigung im Browser geöffnet: {target}",
                                &[("target", &target_name(target))],
                            ),
                            None,
                        ))
                    }),
                    done,
                );
                Task::batch([open, mark])
            }
            KeyMailMsg::ConfirmWks(key, request) => {
                let (Some(account), Some(store)) = (wks_account, store) else {
                    r.seal.key_error = Some(tr(NO_IDENTITY).to_owned());
                    return Task::none();
                };
                if r.seal.key_busy {
                    return Task::none();
                }
                r.seal.key_busy = true;
                r.seal.key_error = None;
                Task::perform(
                    async move {
                        let mail = crypto.wks_response(request.clone()).await?;
                        engines::blocking(move || {
                            queue_mail(
                                &store,
                                &account,
                                &request.address,
                                &request.sender,
                                &mail,
                                "Key publication confirmation",
                            )?;
                            crypto.wks_confirmed(&key, &request.address)?;
                            Ok((
                                tr("Bestätigung gesendet. Dein Anbieter veröffentlicht den \
                                    Schlüssel gleich.")
                                .to_owned(),
                                Some(account),
                            ))
                        })
                        .await
                    },
                    done,
                )
            }
            KeyMailMsg::SetupCode(v) => {
                zeroize::Zeroize::zeroize(&mut *r.seal.setup_code);
                *r.seal.setup_code = v;
                Task::none()
            }
            KeyMailMsg::SetupPassphrase(v) => {
                zeroize::Zeroize::zeroize(&mut *r.seal.setup_passphrase);
                *r.seal.setup_passphrase = v;
                Task::none()
            }
            KeyMailMsg::Setup(payload) => {
                if r.seal.key_busy {
                    return Task::none();
                }
                let code = Secret::new(r.seal.setup_code.as_str());
                let own = (!has_keyring).then(|| Secret::new(r.seal.setup_passphrase.as_str()));
                if own.as_ref().is_some_and(|p| p.expose().is_empty()) {
                    r.seal.key_error = Some(
                        tr("Ohne Schlüsselbund braucht der Schlüssel eine Passphrase.").to_owned(),
                    );
                    return Task::none();
                }
                r.seal.key_busy = true;
                r.seal.key_error = None;
                Task::perform(
                    engines::blocking(move || {
                        let info = crypto.setup_import(
                            &payload,
                            &code,
                            own.as_ref(),
                            secrets.as_deref(),
                        )?;
                        Ok((
                            trf(
                                "Schlüssel eingerichtet: {key}",
                                &[("key", &info.key.to_string())],
                            ),
                            None,
                        ))
                    }),
                    done,
                )
            }
            KeyMailMsg::Done(result) => {
                r.seal.key_busy = false;
                match result {
                    Ok((note, account)) => {
                        zeroize::Zeroize::zeroize(&mut *r.seal.setup_code);
                        zeroize::Zeroize::zeroize(&mut *r.seal.setup_passphrase);
                        r.seal.key_note = Some(note);
                        let id = r.id;
                        let mut tasks = vec![self.load_reader(pane, id)];
                        if let Some(a) = account {
                            tasks.push(Task::done(Message::QueueChanged(a)));
                            tasks.push(Task::done(Message::Outbox(OutboxMsg::Kick)));
                        }
                        self.contacts_sync_keys();
                        Task::batch(tasks)
                    }
                    Err(e) => {
                        r.seal.key_error = Some(e);
                        Task::none()
                    }
                }
            }
        }
    }
}

/// Adressen der Identitäten im selben Konto, die im eigenen Schlüssel fehlen und keinen eigenen
/// Schlüssel haben (für **Adresse hinzufügen**): (Name, Adresse).
pub fn missing_addresses(
    accounts: &[franko_core::account::Account],
    crypto: &crate::crypto::Crypto,
    key: &KeyInfo,
) -> Vec<(String, String)> {
    if key.key.method != Method::OpenPgp || key.revoked {
        return Vec::new();
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for account in accounts {
        if !account.identities.iter().any(|i| key.has_email(&i.address)) {
            continue;
        }
        for i in &account.identities {
            let address = i.address.trim().to_ascii_lowercase();
            if address.is_empty()
                || key.has_email(&address)
                || crypto.own_key_for(Method::OpenPgp, &address).is_some()
                || out.iter().any(|(_, a)| *a == address)
            {
                continue;
            }
            out.push((i.name.clone(), address));
        }
    }
    out
}

fn own_msg(m: OwnKeyMsg) -> Message {
    Message::Keys(super::keys::KeysMsg::Own(m))
}

const EXTENDED: &str = "Gültigkeit verlängert.";
const ADDED: &str = "Adresse hinzugefügt.";
const REVOKED: &str = "Schlüssel widerrufen. Er signiert nicht mehr und wird nicht mehr \
    mitgeschickt.";
pub(crate) const NO_IDENTITY: &str = "Für diese Adresse gibt es keine Identität in Franko.";

/// Schreibt die WKD-Dateien unter `dir`; vorhandene werden ersetzt.
fn write_wkd(dir: &std::path::Path, files: &[franko_crypto::WkdFile]) -> Result<(), String> {
    for f in files {
        let rel = std::path::Path::new(&f.path);
        if rel.is_absolute()
            || rel
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(tr("Ungültiger Dateipfad").to_owned());
        }
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, &f.data).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Text auf der Leiste in der Leseansicht.
pub fn key_mail_text(mail: &KeyMail) -> String {
    match mail {
        KeyMail::Verify { target, email, .. } => trf(
            "{target} bittet dich, {address} für deinen Schlüssel zu bestätigen.",
            &[("target", &target_name(*target)), ("address", email)],
        ),
        KeyMail::Wks { request, .. } => trf(
            "Dein Anbieter fragt, ob er deinen Schlüssel für {address} im Web Key Directory \
            veröffentlichen soll.",
            &[("address", &request.address)],
        ),
        KeyMail::Setup { known: true, .. } => {
            tr("Diese Mail überträgt einen Schlüssel, den Franko schon hat.").to_owned()
        }
        KeyMail::Setup { .. } => tr(
            "Diese Mail überträgt deinen privaten Schlüssel von einem anderen Gerät. Gib den \
            Setup-Code ein, den das andere Gerät angezeigt hat.",
        )
        .to_owned(),
    }
}

pub fn setup_code_hint() -> &'static str {
    tr(SETUP_CODE_HINT)
}
