//! Einstellungsseite „Schlüssel & Zertifikate“ (M12): eigene Schlüssel erzeugen und
//! importieren, exportieren, an eine Mail hängen, fremde Schlüssel prüfen, vertrauen, löschen.

use std::path::PathBuf;

use franko_core::i18n::{tr, trf};
use franko_core::secret::Secret;
use franko_crypto::{KeyInfo, KeyRef, Method};
use franko_store::DraftFile;
use iced::Task;
use zeroize::Zeroizing;

use super::{Franko, Message};
use crate::compose::{self, Draft, FileRef};
use crate::crypto::ImportError;
use crate::sync as engines;

/// Zustand der Seite.
#[derive(Default)]
pub struct KeysPage {
    /// Identität für „Schlüssel erzeugen“ (Index in `compose::identities`).
    pub generate_for: Option<usize>,
    /// Eigene Passphrase für neue Schlüssel, wenn es keinen Schlüsselbund gibt.
    pub own_passphrase: Zeroizing<String>,
    /// Gewählte Datei, die eine Passphrase braucht.
    pub pending: Option<(String, Zeroizing<Vec<u8>>)>,
    pub file_passphrase: Zeroizing<String>,
    /// Export mit privatem Schlüssel: für welchen Schlüssel, mit welcher Passphrase.
    pub export: Option<(KeyRef, Zeroizing<String>)>,
    /// Löschen bestätigen (unumkehrbar).
    pub confirm_delete: Option<KeyRef>,
    pub busy: bool,
    pub note: Option<String>,
    pub error: Option<String>,
    /// Gerade mit **Nicht übernehmen** abgelehnt (Adresse, Fingerabdruck): **Rückgängig**.
    pub rejected: Option<(String, String)>,
    /// Pflege eigener Schlüssel (M17 Teil C).
    pub own: super::own_keys::OwnKeyState,
}

impl std::fmt::Debug for KeysPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeysPage")
            .field("busy", &self.busy)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub enum KeysMsg {
    GenerateFor(usize),
    Generate,
    OwnPassphrase(String),
    Import,
    ImportFile(Option<PathBuf>),
    FileRead(Result<(String, Vec<u8>), String>),
    FilePassphrase(String),
    ImportSubmit,
    ImportCancel,
    Imported(Result<Vec<KeyInfo>, ImportError>),
    Generated(Result<KeyInfo, String>),
    ExportPublic(KeyRef),
    ExportPrivate(KeyRef),
    ExportPassphrase(String),
    ExportPrivateSubmit,
    ExportCancel,
    /// Text für die Datei steht fest: Speicherort wählen.
    ExportReady(KeyRef, bool, Result<String, String>),
    Exported(Result<PathBuf, String>),
    AttachToMail(KeyRef),
    Trust(KeyRef, bool),
    Delete(KeyRef),
    DeleteConfirm,
    DeleteCancel,
    Changed(Result<(), String>),
    /// Angebotene Schlüssel (ADR 0023): übernehmen, ablehnen, Ablehnen zurücknehmen.
    AcceptOffer(String, String),
    RejectOffer(String, String),
    RestoreOffer(String, String),
    OfferRejected(Result<(String, String), String>),
    /// Einstellung **Schlüssel aus Mails**.
    KeyOffers(franko_core::settings::KeyOffers),
    /// Einstellung **Betreff verschlüsseln**.
    EncryptSubject(bool),
    /// Ein Schlüsselverzeichnis wählen oder abwählen.
    Directory(franko_core::settings::KeyDirectory, bool),
    /// **Automatisch suchen**.
    AutoLookup(bool),
    /// **Schlüssel regelmäßig aktualisieren**.
    Refresh(bool),
    /// Eigene Schlüssel pflegen und veröffentlichen.
    Own(super::own_keys::OwnKeyMsg),
}

/// Dateiname für einen exportierten Schlüssel.
fn file_name(key: &KeyRef, private: bool) -> String {
    let short: String = key
        .fingerprint
        .chars()
        .rev()
        .take(16)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    match (key.method, private) {
        (Method::OpenPgp, false) => format!("{short}.asc"),
        (Method::OpenPgp, true) => format!("{short}-privat.asc"),
        (Method::Smime, _) => format!("{short}.pem"),
    }
}

impl Franko {
    /// Gibt es einen dauerhaften Schlüsselbund? Sonst fragt die Seite nach einer Passphrase.
    pub(crate) fn has_keyring(&self) -> bool {
        self.secrets
            .as_ref()
            .is_some_and(|s| s.kind() == franko_secrets::StoreKind::Keyring)
    }

    pub(super) fn own_passphrase(&self) -> Result<Option<Secret>, String> {
        if self.has_keyring() {
            return Ok(None);
        }
        if self.keys.own_passphrase.is_empty() {
            return Err(tr(
                "Ohne Schlüsselbund braucht ein eigener Schlüssel eine Passphrase. Gib sie oben ein.",
            )
            .to_owned());
        }
        Ok(Some(Secret::new(self.keys.own_passphrase.as_str())))
    }

    pub fn keys_update(&mut self, m: KeysMsg) -> Task<Message> {
        match m {
            KeysMsg::KeyOffers(v) => {
                self.settings.crypto.key_offers = v;
                self.save_settings();
                return Task::none();
            }
            KeysMsg::EncryptSubject(v) => {
                self.settings.crypto.encrypt_subject = v;
                self.save_settings();
                return Task::none();
            }
            KeysMsg::Directory(d, on) => {
                let dirs = &mut self.settings.crypto.directories;
                dirs.retain(|x| *x != d);
                if on {
                    dirs.push(d);
                }
                // In der Reihenfolge der Suche speichern.
                self.settings.crypto.directories = self.settings.crypto.directories_in_order();
                self.save_settings();
                return Task::none();
            }
            KeysMsg::AutoLookup(v) => {
                self.settings.crypto.auto_lookup = v;
                self.save_settings();
                return Task::none();
            }
            KeysMsg::Refresh(v) => {
                self.settings.crypto.refresh = v;
                self.save_settings();
                return Task::none();
            }
            KeysMsg::Own(m) => return self.own_key_update(m),
            _ => {}
        }
        let Some(crypto) = self.crypto.clone() else {
            return Task::none();
        };
        let secrets = self.secrets.clone();
        let page = &mut self.keys;
        match m {
            KeysMsg::GenerateFor(i) => {
                page.generate_for = Some(i);
                Task::none()
            }
            KeysMsg::OwnPassphrase(v) => {
                zeroize::Zeroize::zeroize(&mut *page.own_passphrase);
                *page.own_passphrase = v;
                Task::none()
            }
            KeysMsg::Generate => {
                let choices = compose::identities(&self.settings.accounts);
                let Some(identity) = self
                    .keys
                    .generate_for
                    .or((!choices.is_empty()).then_some(0))
                    .and_then(|n| choices.get(n).copied())
                    .and_then(|(a, i)| self.settings.accounts.get(a)?.identities.get(i))
                    .cloned()
                else {
                    return Task::none();
                };
                let own = match self.own_passphrase() {
                    Ok(o) => o,
                    Err(e) => {
                        self.keys.error = Some(e);
                        return Task::none();
                    }
                };
                self.keys.busy = true;
                self.keys.error = None;
                self.keys.note = None;
                Task::perform(
                    engines::blocking(move || {
                        crypto.generate(
                            &identity.name,
                            &identity.address,
                            own.as_ref(),
                            secrets.as_deref(),
                        )
                    }),
                    |r| Message::Keys(KeysMsg::Generated(r)),
                )
            }
            KeysMsg::Generated(r) => {
                page.busy = false;
                match r {
                    Ok(info) => {
                        page.note = Some(trf(
                            "Schlüssel erzeugt: {key}",
                            &[("key", &info.key.to_string())],
                        ));
                        page.own.suggest_publish = Some(info.key);
                    }
                    Err(e) => page.error = Some(e),
                }
                Task::none()
            }
            KeysMsg::Import => Task::perform(
                rfd::AsyncFileDialog::new()
                    .add_filter(
                        tr("Schlüssel und Zertifikate"),
                        &[
                            "asc", "gpg", "pgp", "key", "p12", "pfx", "pem", "crt", "cer", "der",
                        ],
                    )
                    .pick_file(),
                |f| Message::Keys(KeysMsg::ImportFile(f.map(|f| f.path().to_path_buf()))),
            ),
            KeysMsg::ImportFile(None) => Task::none(),
            KeysMsg::ImportFile(Some(path)) => {
                page.error = None;
                page.note = None;
                Task::perform(
                    engines::blocking(move || {
                        let data = std::fs::read(&path).map_err(|e| e.to_string())?;
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        Ok((name, data))
                    }),
                    |r| Message::Keys(KeysMsg::FileRead(r)),
                )
            }
            KeysMsg::FileRead(Err(e)) => {
                page.error = Some(e);
                Task::none()
            }
            KeysMsg::FileRead(Ok((name, data))) => {
                page.pending = Some((name, Zeroizing::new(data)));
                self.import_pending(None)
            }
            KeysMsg::FilePassphrase(v) => {
                zeroize::Zeroize::zeroize(&mut *page.file_passphrase);
                *page.file_passphrase = v;
                Task::none()
            }
            KeysMsg::ImportSubmit => {
                let pass = Secret::new(page.file_passphrase.as_str());
                zeroize::Zeroize::zeroize(&mut *page.file_passphrase);
                self.import_pending(Some(pass))
            }
            KeysMsg::ImportCancel => {
                page.pending = None;
                zeroize::Zeroize::zeroize(&mut *page.file_passphrase);
                page.error = None;
                Task::none()
            }
            KeysMsg::Imported(r) => {
                page.busy = false;
                match r {
                    Ok(list) => {
                        // Zuerst die Kontakte nachziehen (die Seite wird danach neu geliehen).
                        self.contacts_sync_keys();
                        let page = &mut self.keys;
                        page.pending = None;
                        page.error = None;
                        page.note = Some(match list.len() {
                            0 => tr("Die Datei enthielt keinen neuen Schlüssel.").to_owned(),
                            1 => trf(
                                "Importiert: {key}",
                                &[(
                                    "key",
                                    &list[0]
                                        .user_ids
                                        .first()
                                        .cloned()
                                        .unwrap_or_else(|| list[0].key.to_string()),
                                )],
                            ),
                            n => trf("{count} Schlüssel importiert", &[("count", &n)]),
                        });
                    }
                    Err(ImportError::NeedsPassphrase) => page.error = None,
                    Err(e) => page.error = Some(e.message()),
                }
                Task::none()
            }
            KeysMsg::ExportPublic(key) => Task::perform(
                engines::blocking(move || crypto.export_public(&key).map(|t| (key, t))),
                |r| match r {
                    Ok((key, text)) => Message::Keys(KeysMsg::ExportReady(key, false, Ok(text))),
                    Err(e) => Message::Keys(KeysMsg::Exported(Err(e))),
                },
            ),
            KeysMsg::ExportPrivate(key) => {
                page.export = Some((key, Zeroizing::new(String::new())));
                page.error = None;
                Task::none()
            }
            KeysMsg::ExportPassphrase(v) => {
                if let Some((_, p)) = page.export.as_mut() {
                    zeroize::Zeroize::zeroize(&mut **p);
                    **p = v;
                }
                Task::none()
            }
            KeysMsg::ExportCancel => {
                page.export = None;
                Task::none()
            }
            KeysMsg::ExportPrivateSubmit => {
                let Some((key, pass)) = page.export.take() else {
                    return Task::none();
                };
                let pass = Secret::new(pass.as_str());
                Task::perform(
                    engines::blocking(move || {
                        crypto
                            .export_secret(&key, &pass, secrets.as_deref())
                            .map(|t| (key, t))
                    }),
                    |r| match r {
                        Ok((key, text)) => Message::Keys(KeysMsg::ExportReady(key, true, Ok(text))),
                        Err(e) => Message::Keys(KeysMsg::Exported(Err(e))),
                    },
                )
            }
            KeysMsg::ExportReady(key, private, text) => {
                let text = match text {
                    Ok(t) => Zeroizing::new(t),
                    Err(e) => {
                        page.error = Some(e);
                        return Task::none();
                    }
                };
                Task::perform(
                    async move {
                        let Some(file) = rfd::AsyncFileDialog::new()
                            .set_file_name(file_name(&key, private))
                            .save_file()
                            .await
                        else {
                            return Err(String::new());
                        };
                        let path = file.path().to_path_buf();
                        engines::blocking(move || {
                            write_file(&path, text.as_bytes(), private)?;
                            Ok(path)
                        })
                        .await
                    },
                    |r| Message::Keys(KeysMsg::Exported(r)),
                )
            }
            KeysMsg::Exported(r) => {
                match r {
                    Ok(path) => {
                        page.note = Some(trf(
                            "Gespeichert: {path}",
                            &[("path", &path.display().to_string())],
                        ))
                    }
                    Err(e) if e.is_empty() => {}
                    Err(e) => page.error = Some(e),
                }
                Task::none()
            }
            KeysMsg::AttachToMail(key) => {
                let text = match crypto.export_public(&key) {
                    Ok(t) => t,
                    Err(e) => {
                        page.error = Some(e);
                        return Task::none();
                    }
                };
                self.mail_with_key(&key, text)
            }
            KeysMsg::Trust(key, trusted) => Task::perform(
                engines::blocking(move || crypto.set_trusted(&key, trusted)),
                |r| Message::Keys(KeysMsg::Changed(r)),
            ),
            KeysMsg::Delete(key) => {
                page.confirm_delete = Some(key);
                Task::none()
            }
            KeysMsg::DeleteCancel => {
                page.confirm_delete = None;
                Task::none()
            }
            KeysMsg::DeleteConfirm => {
                let Some(key) = page.confirm_delete.take() else {
                    return Task::none();
                };
                Task::perform(
                    engines::blocking(move || crypto.delete(&key, secrets.as_deref())),
                    |r| Message::Keys(KeysMsg::Changed(r)),
                )
            }
            KeysMsg::Changed(r) => {
                match r {
                    Ok(()) => self.contacts_sync_keys(),
                    Err(e) => page.error = Some(e),
                }
                Task::none()
            }
            KeysMsg::AcceptOffer(email, fpr) => {
                page.rejected = None;
                Task::perform(
                    engines::blocking(move || crypto.accept_offer(&email, &fpr)),
                    |r| Message::Keys(KeysMsg::Changed(r)),
                )
            }
            KeysMsg::RejectOffer(email, fpr) => Task::perform(
                engines::blocking(move || crypto.reject_offer(&email, &fpr).map(|()| (email, fpr))),
                |r| Message::Keys(KeysMsg::OfferRejected(r)),
            ),
            KeysMsg::OfferRejected(r) => {
                match r {
                    Ok(rejected) => page.rejected = Some(rejected),
                    Err(e) => page.error = Some(e),
                }
                Task::none()
            }
            KeysMsg::RestoreOffer(email, fpr) => {
                page.rejected = None;
                Task::perform(
                    engines::blocking(move || crypto.restore_offer(&email, &fpr)),
                    |r| Message::Keys(KeysMsg::Changed(r)),
                )
            }
            // Oben behandelt.
            KeysMsg::KeyOffers(_)
            | KeysMsg::EncryptSubject(_)
            | KeysMsg::Directory(..)
            | KeysMsg::AutoLookup(_)
            | KeysMsg::Refresh(_)
            | KeysMsg::Own(_) => Task::none(),
        }
    }

    fn import_pending(&mut self, file_passphrase: Option<Secret>) -> Task<Message> {
        let (Some(crypto), Some((_, data))) = (self.crypto.clone(), self.keys.pending.as_ref())
        else {
            return Task::none();
        };
        let own = match self.own_passphrase() {
            Ok(o) => o,
            Err(e) => {
                self.keys.error = Some(e);
                return Task::none();
            }
        };
        let data = data.clone();
        let secrets = self.secrets.clone();
        self.keys.busy = true;
        Task::perform(
            engines::blocking(move || {
                Ok(crypto.import(
                    &data,
                    file_passphrase.as_ref(),
                    own.as_ref(),
                    secrets.as_deref(),
                ))
            }),
            |r: Result<_, String>| {
                Message::Keys(KeysMsg::Imported(
                    r.map_err(ImportError::Failed).and_then(|r| r),
                ))
            },
        )
    }

    /// „An Mail anhängen“: neues Fenster mit dem öffentlichen Schlüssel als Anhang.
    fn mail_with_key(&mut self, key: &KeyRef, text: String) -> Task<Message> {
        let account = self.current_account();
        let (id, mode) = match account.and_then(|i| self.settings.accounts.get(i)) {
            Some(a) => (
                Some(a.id.clone()),
                a.identities.first().map(|i| i.editor).unwrap_or_default(),
            ),
            None => (None, Default::default()),
        };
        let mut draft = Draft::new(compose::unique(), id, 0, mode);
        let name = file_name(key, false);
        let mime = match key.method {
            Method::OpenPgp => "application/pgp-keys",
            Method::Smime => "application/x-x509-user-cert",
        };
        draft.files.push(FileRef {
            file: 1,
            name: name.clone(),
            mime: mime.to_owned(),
            size: text.len() as u64,
            inline: false,
        });
        draft.next_file = 2;
        self.crypto_defaults(&mut draft, false);
        let file = DraftFile {
            file: 1,
            name,
            mime: mime.to_owned(),
            data: text.into_bytes(),
        };
        self.open_composer(draft, vec![file], None)
    }
}

/// Schreibt eine Exportdatei; mit privatem Schlüssel nur für den eigenen Benutzer lesbar.
fn write_file(path: &std::path::Path, data: &[u8], private: bool) -> Result<(), String> {
    #[cfg(unix)]
    if private {
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt as _;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| e.to_string())?;
        return f.write_all(data).map_err(|e| e.to_string());
    }
    let _ = private;
    std::fs::write(path, data).map_err(|e| e.to_string())
}
