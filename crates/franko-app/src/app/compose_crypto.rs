//! Signieren und Verschlüsseln im Verfassen-Fenster (M12): Schalter, fehlende Empfängerschlüssel,
//! Schlüsselsuche, Passphrase für den Signaturschlüssel, versiegelte Entwürfe.

use franko_core::account::{CryptoMethod, Identity};
use franko_core::i18n::{tr, trf};
use franko_core::secret::Secret;
use franko_crypto::{KeyInfo, KeyRef, Method};
use franko_store::{DraftFile, Store};
use iced::{Task, window};

use super::{Franko, Message};
use crate::app::compose::ComposeMsg;
use crate::compose::{self, Draft};
use crate::crypto::{Announced, Crypto, Opener, ProtectRequest, SEALED_MAGIC};
use crate::sync as engines;

/// Was Signieren und Verschlüsseln für einen Entwurf bedeuten – aus der Schlüsselablage im
/// Arbeitsspeicher (kein Plattenzugriff, kein Netz).
#[derive(Debug, Clone, Default)]
pub struct CryptoPlan {
    /// Die Schlüsselablage ist offen.
    pub available: bool,
    pub method: Option<Method>,
    /// Eigener Schlüssel der Identität für das gewählte Verfahren.
    pub own: Option<KeyInfo>,
    /// Empfänger ohne Schlüssel (Adressen in Kleinbuchstaben).
    pub missing: Vec<String>,
    /// Zahl der Empfänger mit gültiger Adresse.
    pub recipients: usize,
    /// Empfänger ohne Schlüssel, für die einer angeboten ist (Adresse, Fingerabdruck).
    pub offered: Vec<(String, String)>,
}

impl CryptoPlan {
    pub fn can_sign(&self) -> bool {
        self.own.as_ref().is_some_and(|k| k.can_sign)
    }

    /// Verschlüsseln geht: eigener Schlüssel da (für die Kopie in Gesendet) und alle Empfänger
    /// haben einen.
    pub fn can_encrypt(&self) -> bool {
        self.own.is_some() && self.missing.is_empty() && self.recipients > 0
    }

    /// Hat dieser Empfänger (Adresse) keinen Schlüssel?
    pub fn lacks(&self, address: &str) -> bool {
        self.missing.iter().any(|m| m.eq_ignore_ascii_case(address))
    }

    /// Ist für diesen Empfänger ein Schlüssel angeboten?
    pub fn offered_for(&self, address: &str) -> Option<&str> {
        self.offered
            .iter()
            .find(|(m, _)| m.eq_ignore_ascii_case(address))
            .map(|(_, fpr)| fpr.as_str())
    }
}

/// Verfahren der Identität als Verfahren der Bibliothek.
pub fn method_of(identity: &Identity) -> Method {
    match identity.crypto {
        CryptoMethod::OpenPgp => Method::OpenPgp,
        CryptoMethod::Smime => Method::Smime,
    }
}

/// Liest Dateien eines Entwurfs; versiegelte (siehe [`Crypto::seal`]) werden im Speicher
/// entschlüsselt.
pub fn draft_files(
    store: &Store,
    id: &str,
    opener: Option<&Opener>,
) -> Result<Vec<DraftFile>, String> {
    let mut files = store.draft_files(id).map_err(|e| e.to_string())?;
    for f in &mut files {
        if f.data.starts_with(SEALED_MAGIC) {
            let Some(o) = opener else {
                return Err(tr("Die Schlüsselablage ist nicht verfügbar.").to_owned());
            };
            f.data = o.crypto.unseal(&f.data, o.secrets.as_deref())?.to_vec();
        }
    }
    Ok(files)
}

/// Legt eine Datei zum Entwurf, mit `seal` versiegelt.
pub fn put_file(
    store: &Store,
    id: &str,
    file: &DraftFile,
    now: i64,
    seal: Option<&(Crypto, KeyRef)>,
) -> Result<(), String> {
    match seal {
        Some((crypto, own)) => {
            let sealed = DraftFile {
                data: crypto.seal(&file.data, own)?,
                ..file.clone()
            };
            store.draft_file_put(id, &sealed, now)
        }
        None => store.draft_file_put(id, file, now),
    }
    .map_err(|e| e.to_string())
}

impl Franko {
    fn identity_of(&self, draft: &Draft) -> Option<&Identity> {
        let account = draft.account.as_ref()?;
        self.settings
            .accounts
            .iter()
            .find(|a| &a.id == account)?
            .identities
            .get(draft.identity)
    }

    /// Plan für einen Entwurf (Schalter, Chips, Hinweise).
    pub fn crypto_plan(&self, draft: &Draft) -> CryptoPlan {
        let (Some(crypto), Some(identity)) = (&self.crypto, self.identity_of(draft)) else {
            return CryptoPlan::default();
        };
        let method = method_of(identity);
        let now = super::unix_now();
        let own = crypto
            .own_key_for(method, &identity.address)
            .filter(|k| !k.revoked && !k.expired_at(now));
        let emails = compose::recipient_emails(draft);
        let refs: Vec<&str> = emails.iter().map(String::as_str).collect();
        let missing = crypto.missing_for(method, &refs);
        let offered = if method == Method::OpenPgp {
            missing
                .iter()
                .filter_map(|m| Some((m.clone(), crypto.offer_for(m)?.fingerprint)))
                .collect()
        } else {
            Vec::new()
        };
        CryptoPlan {
            available: true,
            method: Some(method),
            own,
            missing,
            recipients: emails.len(),
            offered,
        }
    }

    /// Vorgaben eines neuen Entwurfs: signieren nach der Identität; Antworten auf verschlüsselte
    /// Mails werden wieder verschlüsselt (wenn möglich) und liegen versiegelt im Cache.
    pub(super) fn crypto_defaults(&self, draft: &mut Draft, from_encrypted: bool) {
        let plan = self.crypto_plan(draft);
        draft.sign = self.identity_of(draft).is_some_and(|i| i.sign) && plan.can_sign();
        if from_encrypted {
            draft.confidential = true;
            if plan.own.is_some() {
                draft.encrypt = true;
                draft.encrypt_decided = true;
            }
        }
    }

    /// Schlüssel zum Versiegeln des Entwurfs im Cache: nur bei „Verschlüsseln“ oder einer
    /// Antwort auf eine verschlüsselte Mail. Vorrang hat der Schlüssel der Identität, sonst
    /// irgendein eigener Schlüssel ihrer Adresse.
    pub(super) fn seal_key(&self, draft: &Draft) -> Option<(Crypto, KeyRef)> {
        if !(draft.encrypt || draft.confidential) {
            return None;
        }
        let crypto = self.crypto.clone()?;
        let address = self
            .identity_of(draft)
            .map(|i| (method_of(i), i.address.clone()));
        let key = address
            .and_then(|(method, address)| {
                crypto.own_key_for(method, &address).or_else(|| {
                    [Method::OpenPgp, Method::Smime]
                        .into_iter()
                        .find_map(|m| crypto.own_key_for(m, &address))
                })
            })
            // Hat die Identität keinen eigenen Schlüssel, versiegelt irgendein eigener: Es geht
            // nur darum, dass der Entwurf nirgends im Klartext liegt.
            .or_else(|| {
                crypto
                    .list()
                    .into_iter()
                    .find(|k| k.has_secret && k.can_encrypt && !k.revoked)
            })?;
        Some((crypto, key.key))
    }

    /// Darf der Entwurf abgelegt werden? Vertrauliche Entwürfe nur versiegelt (ADR 0020); ohne
    /// jeden eigenen Schlüssel bleibt er nur im Fenster.
    pub(super) fn may_store(&self, draft: &Draft) -> bool {
        !(draft.encrypt || draft.confidential) || self.seal_key(draft).is_some()
    }

    /// Soll *Verschlüsseln* von selbst an sein (ADR 0023)? Mit *Verschlüsseln, wenn möglich*
    /// der Identität oder wenn Identität und alle Empfänger `prefer-encrypt=mutual` wollen –
    /// immer nur, wenn alle Empfänger einen angenommenen Schlüssel haben.
    fn wants_encryption(&self, draft: &Draft, plan: &CryptoPlan) -> bool {
        let (Some(crypto), Some(identity)) = (&self.crypto, self.identity_of(draft)) else {
            return false;
        };
        if !plan.can_encrypt() {
            return false;
        }
        let mutual = || {
            identity.prefer_encrypt
                && plan.method == Some(Method::OpenPgp)
                && compose::recipient_emails(draft)
                    .iter()
                    .all(|e| crypto.prefers_encryption(e))
        };
        identity.encrypt_when_possible || mutual()
    }

    /// Schaltet *Verschlüsseln* von selbst ein bzw. wieder aus, solange es niemand von Hand
    /// geschaltet hat.
    pub(super) fn crypto_auto_encrypt(&mut self, window: window::Id) {
        let Some(c) = self.composers.get(&window) else {
            return;
        };
        if c.draft.encrypt_decided {
            return;
        }
        let plan = self.crypto_plan(&c.draft);
        let want = self.wants_encryption(&c.draft, &plan);
        let Some(c) = self.composers.get_mut(&window) else {
            return;
        };
        if want && !c.draft.encrypt {
            c.draft.encrypt = true;
            c.encrypt_auto = true;
        } else if !want && c.draft.encrypt && c.encrypt_auto {
            c.draft.encrypt = false;
            c.encrypt_auto = false;
        }
    }

    /// Identität gewechselt: Signieren folgt ihr, Verschlüsseln geht aus, wenn die neue
    /// Identität keinen Schlüssel hat.
    pub(super) fn crypto_identity_changed(&mut self, window: window::Id) {
        let Some(draft) = self.composers.get(&window).map(|c| c.draft.clone()) else {
            return;
        };
        let plan = self.crypto_plan(&draft);
        let sign = self.identity_of(&draft).is_some_and(|i| i.sign) && plan.can_sign();
        if let Some(c) = self.composers.get_mut(&window) {
            c.draft.sign = sign;
            if plan.own.is_none() {
                c.draft.encrypt = false;
            }
        }
    }

    /// **Automatisch suchen** (ADR 0023): Empfänger ohne OpenPGP-Schlüssel einmal je Fenster in
    /// den gewählten Verzeichnissen suchen, wenn die Identität selbst einen hat. Im Hintergrund;
    /// was gerade erst gesucht wurde, fragt der Dienst nicht wieder.
    pub(super) fn crypto_auto_lookup(&mut self, window: window::Id) -> Task<Message> {
        if !self.settings.crypto.auto_lookup || self.settings.crypto.directories.is_empty() {
            return Task::none();
        }
        let Some(crypto) = self.crypto.clone() else {
            return Task::none();
        };
        let Some(plan) = self
            .composers
            .get(&window)
            .map(|c| self.crypto_plan(&c.draft))
        else {
            return Task::none();
        };
        if plan.method != Some(Method::OpenPgp) || plan.own.is_none() {
            return Task::none();
        }
        let dirs = self.settings.crypto.directories_in_order();
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        let new: Vec<String> = plan
            .missing
            .iter()
            .filter(|m| plan.offered_for(m).is_none() && !c.auto_looked.contains(*m))
            .cloned()
            .collect();
        if new.is_empty() {
            return Task::none();
        }
        c.auto_looked.extend(new.iter().cloned());
        Task::perform(
            async move { crypto.lookup(new, dirs, false).await },
            move |found| Message::Compose(window, ComposeMsg::KeysLooked(found, true)),
        )
    }

    pub(super) fn compose_crypto(&mut self, window: window::Id, msg: ComposeMsg) -> Task<Message> {
        let plan = match self.composers.get(&window) {
            Some(c) => self.crypto_plan(&c.draft),
            None => return Task::none(),
        };
        let crypto = self.crypto.clone();
        let secrets = self.secrets.clone();
        let Some(c) = self.composers.get_mut(&window) else {
            return Task::none();
        };
        match msg {
            ComposeMsg::ToggleSign => {
                if plan.can_sign() || c.draft.sign {
                    c.draft.sign = !c.draft.sign;
                }
                c.problem = None;
                self.after_change(window)
            }
            ComposeMsg::ToggleEncrypt => {
                // Einschalten geht auch mit fehlenden Schlüsseln: die Chips zeigen dann, wer
                // fehlt, und Senden bleibt gesperrt.
                if plan.own.is_some() || c.draft.encrypt {
                    c.draft.encrypt = !c.draft.encrypt;
                    c.draft.encrypt_decided = true;
                    c.encrypt_auto = false;
                }
                c.problem = None;
                self.after_change(window)
            }
            ComposeMsg::SuggestEncrypt(accept) => {
                c.draft.encrypt_decided = true;
                if accept {
                    c.draft.encrypt = true;
                }
                self.after_change(window)
            }
            ComposeMsg::SignOnly => {
                c.draft.encrypt = false;
                c.draft.encrypt_decided = true;
                if plan.can_sign() {
                    c.draft.sign = true;
                }
                c.problem = None;
                self.after_change(window)
            }
            ComposeMsg::LookupKeys => {
                let Some(crypto) = crypto else {
                    return Task::none();
                };
                if c.lookup_busy || plan.missing.is_empty() {
                    return Task::none();
                }
                c.lookup_busy = true;
                c.lookup_note = None;
                let missing = plan.missing.clone();
                let dirs = self.settings.crypto.directories_in_order();
                Task::perform(
                    async move { crypto.lookup(missing, dirs, true).await },
                    move |found| Message::Compose(window, ComposeMsg::KeysLooked(found, false)),
                )
            }
            ComposeMsg::KeysLooked(found, auto) => {
                if !auto {
                    c.lookup_busy = false;
                }
                self.crypto_auto_encrypt(window);
                let still = self
                    .composers
                    .get(&window)
                    .map(|c| self.crypto_plan(&c.draft).missing)
                    .unwrap_or_default();
                if let Some(c) = self.composers.get_mut(&window) {
                    let note = if !found.found.is_empty() && still.is_empty() {
                        Some(tr("Schlüssel gefunden – Verschlüsseln ist jetzt möglich.").to_owned())
                    } else if !found.found.is_empty() {
                        Some(trf(
                            "Gefunden: {found}. Weiter ohne Schlüssel: {missing}",
                            &[
                                ("found", &found.found.join(", ")),
                                ("missing", &still.join(", ")),
                            ],
                        ))
                    } else if auto || !found.offered.is_empty() {
                        None
                    } else {
                        Some(tr("Kein Schlüssel gefunden.").to_owned())
                    };
                    if note.is_some() || !auto {
                        c.lookup_note = note;
                    }
                }
                self.contacts_sync_keys();
                Task::none()
            }
            ComposeMsg::AcceptOffer(email, fpr) => {
                let Some(crypto) = crypto else {
                    return Task::none();
                };
                Task::perform(
                    engines::blocking(move || crypto.accept_offer(&email, &fpr)),
                    move |r| Message::Compose(window, ComposeMsg::OfferAccepted(r)),
                )
            }
            ComposeMsg::OfferAccepted(result) => {
                if let Err(e) = result {
                    c.problem = Some(e);
                }
                self.after_change(window)
            }
            ComposeMsg::SignPassphrase(value) => {
                if let Some((_, input)) = c.unlock.as_mut() {
                    zeroize::Zeroize::zeroize(&mut **input);
                    **input = value;
                }
                Task::none()
            }
            ComposeMsg::UnlockSigner => {
                let (Some((key, input)), Some(crypto)) = (c.unlock.as_mut(), crypto) else {
                    return Task::none();
                };
                if input.is_empty() {
                    return Task::none();
                }
                let key = key.clone();
                let passphrase = Secret::new(input.as_str());
                zeroize::Zeroize::zeroize(&mut **input);
                Task::perform(
                    engines::blocking(move || crypto.unlock(&key, &passphrase, secrets.as_deref())),
                    move |r| Message::Compose(window, ComposeMsg::SignerUnlocked(r)),
                )
            }
            ComposeMsg::SignerUnlocked(result) => match result {
                Ok(()) => {
                    c.unlock = None;
                    c.problem = None;
                    self.compose_update(window, ComposeMsg::Send)
                }
                Err(e) => {
                    c.problem = Some(e);
                    Task::none()
                }
            },
            ComposeMsg::Locked(key) => {
                c.sending = false;
                c.problem = Some(trf(
                    "Der Schlüssel {key} ist gesperrt – Passphrase eingeben.",
                    &[("key", &crate::crypto::key_label(&key))],
                ));
                c.unlock = Some((key, Default::default()));
                Task::none()
            }
            _ => Task::none(),
        }
    }

    /// Prüft vor dem Senden: Verschlüsseln nie ohne alle Schlüssel, Signieren nur mit eigenem
    /// Schlüssel. `Err`: Hinweis für das Fenster.
    pub(super) fn crypto_send_check(&self, draft: &Draft) -> Result<Option<SendCrypto>, String> {
        if !(draft.sign || draft.encrypt) {
            return Ok(None);
        }
        let plan = self.crypto_plan(draft);
        let (Some(crypto), Some(method)) = (self.crypto.clone(), plan.method) else {
            return Err(tr("Die Schlüsselablage ist nicht verfügbar.").to_owned());
        };
        let Some(own) = plan.own.clone() else {
            return Err(trf(
                "Für diese Identität gibt es keinen eigenen {method}-Schlüssel.",
                &[("method", &crate::crypto::method_name(method))],
            ));
        };
        if draft.encrypt && !plan.missing.is_empty() {
            return Err(trf(
                "Verschlüsseln ist eingeschaltet, aber für {list} fehlt ein Schlüssel. Suche den \
                 Schlüssel oder sende nur signiert.",
                &[("list", &plan.missing.join(", "))],
            ));
        }
        if draft.encrypt && plan.recipients == 0 {
            return Err(tr("Verschlüsseln braucht mindestens einen Empfänger.").to_owned());
        }
        Ok(Some(SendCrypto {
            crypto,
            secrets: self.secrets.clone(),
            method,
            sign: draft.sign.then(|| own.key.clone()),
            encrypt: draft.encrypt,
            own: own.key,
            protect_headers: draft.encrypt && self.settings.crypto.encrypt_subject,
        }))
    }

    /// Den eigenen OpenPGP-Schlüssel mitschicken (ADR 0023): `Autocrypt:` in jeder Mail einer
    /// Adresse mit eigenem gültigem Schlüssel, `OpenPGP:` in signierten Mails, auf Wunsch als
    /// Anhang. `None`: nichts mitzuschicken.
    pub(super) fn crypto_announce(&self, draft: &Draft) -> Option<Announce> {
        let identity = self.identity_of(draft)?;
        let crypto = self.crypto.clone()?;
        let now = super::unix_now();
        let own = crypto
            .own_key_for(Method::OpenPgp, &identity.address)
            .filter(|k| !k.revoked && !k.expired_at(now) && k.can_encrypt)?;
        let a = Announce {
            crypto,
            own: own.key,
            addr: identity.address.trim().to_ascii_lowercase(),
            prefer_encrypt: identity.prefer_encrypt,
            autocrypt: identity.autocrypt,
            header: draft.sign,
            attach: identity.attach_key,
        };
        (a.autocrypt || a.header || a.attach).then_some(a)
    }
}

/// Was eine ausgehende Mail über den eigenen OpenPGP-Schlüssel mitbringt (ADR 0023).
#[derive(Clone)]
pub struct Announce {
    pub crypto: Crypto,
    pub own: KeyRef,
    pub addr: String,
    pub prefer_encrypt: bool,
    /// `Autocrypt:` mitschicken.
    pub autocrypt: bool,
    /// `OpenPGP:` mitschicken (signierte Mails).
    pub header: bool,
    /// Öffentlichen Schlüssel anhängen.
    pub attach: bool,
}

impl Announce {
    /// Kopfzeilen und Anhang aus der Schlüsselablage. Blockierend.
    pub fn load(&self) -> Option<Announced> {
        self.crypto
            .announce(&self.own, &self.addr, self.prefer_encrypt)
    }

    /// *Öffentlichen Schlüssel anhängen*: `OpenPGP_0x….asc` als `application/pgp-keys`.
    pub fn attach_to(&self, a: &Announced, mail: &mut franko_mime::compose::Outgoing) {
        if self.attach {
            mail.attachments.push(franko_mime::compose::OutAttachment {
                name: a.key_name.clone(),
                mime: "application/pgp-keys".to_owned(),
                data: a.key.clone(),
            });
        }
    }

    /// `Autocrypt:` und `OpenPGP:` in die gebaute Mail.
    pub fn headers(&self, a: &Announced, raw: &[u8]) -> Vec<u8> {
        let mut out = raw.to_vec();
        if self.autocrypt {
            out = franko_crypto::mime::add_header(&out, "Autocrypt", &a.autocrypt);
        }
        if self.header {
            out = franko_crypto::mime::add_header(&out, "OpenPGP", &a.openpgp);
        }
        out
    }
}

/// Was der Versand-Task zum Schützen der Mail braucht.
#[derive(Clone)]
pub struct SendCrypto {
    pub crypto: Crypto,
    pub secrets: Option<std::sync::Arc<dyn franko_secrets::SecretStore>>,
    pub method: Method,
    pub sign: Option<KeyRef>,
    pub encrypt: bool,
    pub own: KeyRef,
    /// Beim Verschlüsseln die Kopfzeilen schützen (*Betreff verschlüsseln*).
    pub protect_headers: bool,
}

/// Warum der Versand-Task scheiterte.
pub enum SendFail {
    Text(String),
    Locked(KeyRef),
}

impl From<String> for SendFail {
    fn from(e: String) -> Self {
        SendFail::Text(e)
    }
}

impl SendCrypto {
    /// Schützt Versandfassung und Kopie (die Kopie bekommt dieselbe geschützte Entität, damit
    /// sie mit dem eigenen Schlüssel lesbar bleibt). Blockierend.
    pub fn protect(
        &self,
        raw: &[u8],
        copy: Option<&[u8]>,
        recipients: &[String],
    ) -> Result<(Vec<u8>, Option<Vec<u8>>), SendFail> {
        let protected = self
            .crypto
            .protect_with(
                raw,
                &ProtectRequest {
                    method: self.method,
                    sign: self.sign.as_ref(),
                    encrypt_to: self.encrypt.then_some(recipients),
                    own: Some(&self.own),
                    protect_headers: self.hides_subject(),
                    gossip: self.encrypt && self.method == Method::OpenPgp,
                },
                self.secrets.as_deref(),
            )
            .map_err(|e| match e {
                crate::crypto::ProtectError::Locked(key) => SendFail::Locked(key),
                other => SendFail::Text(other.message()),
            })?;
        let copy = copy.map(|c| {
            let c = if self.hides_subject() {
                franko_crypto::mime::obscure_outer(c)
            } else {
                c.to_vec()
            };
            franko_crypto::mime::with_entity_of(&c, &protected)
        });
        Ok((protected, copy))
    }

    /// Steht außen nur „[...]“ als Betreff?
    pub fn hides_subject(&self) -> bool {
        self.encrypt && self.protect_headers
    }
}
