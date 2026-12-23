//! Signierte und verschlüsselte Mails öffnen: entschlüsseln (nur im Speicher), Signaturen prüfen
//! und für die Siegel bewerten.
//!
//! Entschlüsselte Inhalte ([`Opened::message`], [`Opened::signed_entity`]) gehören nie in Cache,
//! Volltextindex oder Log; sie werden beim Verwerfen überschrieben (`Zeroizing`).

use zeroize::Zeroizing;

use crate::detect::{self, CryptoKind, find_inline, line_start};
use crate::discovery::{self, Autocrypt, short};
use crate::error::{CryptoError, Result};
use crate::mime;
use crate::openpgp::{self, Issuer, Outcome, PgpCheck};
use crate::smime::{self, Cert, SmimeCheck};
use crate::store::Received;
use crate::store::{KeySource, KeyStore, Unlocked, UnlockedKey, now_unix};
use crate::trust::{self, TrustAnchors};
use crate::types::{KeyRef, Method, Notes, Seal, SignatureReport, Verdict};
use franko_core::settings::KeyOffers;

/// Wie tief Schichten verschachtelt sein dürfen (signiert in verschlüsselt in signiert …).
const MAX_LAYERS: usize = 4;

/// Was zum Öffnen gebraucht wird.
pub struct OpenContext<'a> {
    /// Entsperrte eigene Schlüssel (zum Entschlüsseln). Leer: nur Signaturen prüfen.
    pub keys: &'a [&'a UnlockedKey],
    /// Vertrauensanker für S/MIME, z. B. [`TrustAnchors::system`].
    pub anchors: &'a TrustAnchors,
    /// Prüfzeitpunkt (Unix-Sekunden) für Ablauf und „läuft bald ab“.
    pub now: i64,
    /// Was mit Schlüsseln geschieht, die in der Mail mitkommen (Gossip, Anhang im
    /// verschlüsselten Teil) und mit Schlüsseln, die nur angeboten sind (ADR 0023).
    pub offers: KeyOffers,
}

impl<'a> OpenContext<'a> {
    /// Mit der aktuellen Uhrzeit.
    pub fn new(keys: &'a [&'a UnlockedKey], anchors: &'a TrustAnchors) -> Self {
        Self {
            keys,
            anchors,
            now: now_unix(),
            offers: KeyOffers::Ask,
        }
    }
}

/// Womit eine Mail verschlüsselt war.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encryption {
    pub method: Method,
    /// Eigener Schlüssel, mit dem entschlüsselt wurde.
    pub key: KeyRef,
}

/// Eine geöffnete Mail.
pub struct Opened {
    /// Aufbau der äußersten Schicht.
    pub kind: CryptoKind,
    /// Die Mail zum Anzeigen: äußere Kopfzeilen (bzw. geschützte innere, RFC 9788) und der
    /// entschlüsselte, ausgepackte Inhalt. Nur im Speicher halten.
    pub message: Zeroizing<Vec<u8>>,
    /// Die signierte innere MIME-Entität, byte-genau – auch bei ungültiger Signatur.
    pub signed_entity: Option<Zeroizing<Vec<u8>>>,
    /// Gesetzt, wenn die Mail verschlüsselt war (Schloss).
    pub encryption: Option<Encryption>,
    /// Geprüfte Signaturen (meist eine).
    pub signatures: Vec<SignatureReport>,
}

impl std::fmt::Debug for Opened {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Opened")
            .field("kind", &self.kind)
            .field("message", &format_args!("<{} Bytes>", self.message.len()))
            .field("encryption", &self.encryption)
            .field("signatures", &self.signatures)
            .finish_non_exhaustive()
    }
}

impl Opened {
    /// Gesamturteil: rot, wenn eine Signatur ungültig ist; grün, wenn alle gültig sind; sonst
    /// das erste andere Urteil. `None` ohne Signatur.
    pub fn verdict(&self) -> Option<Verdict> {
        if self.signatures.is_empty() {
            return None;
        }
        if self
            .signatures
            .iter()
            .any(|s| s.verdict == Verdict::Invalid)
        {
            return Some(Verdict::Invalid);
        }
        Some(
            self.signatures
                .iter()
                .map(|s| s.verdict)
                .find(|v| *v != Verdict::Valid)
                .unwrap_or(Verdict::Valid),
        )
    }

    /// Siegel für den Mailkopf; `None` ohne Signatur.
    pub fn seal(&self) -> Option<Seal> {
        self.verdict().map(Verdict::seal)
    }
}

/// Öffnet eine Mail: entschlüsselt (mit den Schlüsseln aus `ctx`), prüft Signaturen und packt
/// bis zum eigentlichen Inhalt aus. Unverschlüsselte, unsignierte Mails kommen unverändert
/// zurück.
///
/// Die Ablage wird fortgeschrieben: Trust on first use für OpenPGP (erster Schlüssel je
/// Adresse), Zertifikate aus gültig signierten S/MIME-Mails (für späteres Verschlüsseln).
///
/// Fehler: [`CryptoError::Locked`] – ein eigener Schlüssel passt, ist aber nicht entsperrt (die
/// App fragt nach der Passphrase und versucht es erneut); [`CryptoError::NoSecretKey`] – kein
/// eigener Schlüssel passt; [`CryptoError::TooLarge`], [`CryptoError::Unsupported`],
/// [`CryptoError::Malformed`], [`CryptoError::Decrypt`].
pub fn open_message(raw: &[u8], store: &mut KeyStore, ctx: &OpenContext<'_>) -> Result<Opened> {
    let (opened, gossip) = open_once(raw, store, ctx)?;
    if opened.encryption.is_none() {
        return Ok(opened);
    }
    // Schlüssel aus dem verschlüsselten Teil: Gossip für die Empfänger, Anhang des Absenders.
    let data = mime::normalize_crlf(raw);
    let (head, _) = mime::split_head(&data);
    let fields = mime::fields(head);
    let sender = mime::field(&fields, "from").and_then(mime::address_of);
    let message_id = mime::field(&fields, "message-id").map(|m| m.trim().to_owned());
    let mut recipients = mime::visible_recipients(&data);
    for r in mime::visible_recipients(&opened.message) {
        if !recipients.contains(&r) {
            recipients.push(r);
        }
    }
    let receive_gossip = |store: &mut KeyStore, gossip: &[Autocrypt]| {
        for g in gossip {
            if !recipients.contains(&g.addr) || sender.as_deref() == Some(g.addr.as_str()) {
                continue;
            }
            if let Err(e) = store.receive_key(
                &g.addr,
                &g.keydata,
                KeySource::Gossip,
                message_id.as_deref(),
                ctx.offers,
            ) {
                tracing::debug!(error = %e, "Gossip-Schlüssel nicht übernommen");
            }
        }
    };
    receive_gossip(store, &gossip);
    let mut sender_changed = false;
    if let Some(sender) = &sender {
        for data in discovery::attached_keys(&opened.message) {
            match store.receive_key(
                sender,
                &data,
                KeySource::Attachment,
                message_id.as_deref(),
                ctx.offers,
            ) {
                Ok(Received::Nothing) => {}
                Ok(_) => sender_changed = true,
                Err(e) => tracing::debug!(error = %e, "Angehängter Schlüssel nicht übernommen"),
            }
        }
    }
    // Der Schlüssel zur Signatur kam erst mit: noch einmal prüfen. Jetzt stimmt die Signatur
    // womöglich, dann zählt auch das Gossip der Mail.
    if sender_changed
        && opened
            .signatures
            .iter()
            .any(|s| s.verdict == Verdict::NoPublicKey)
    {
        let (again, gossip) = open_once(raw, store, ctx)?;
        receive_gossip(store, &gossip);
        return Ok(again);
    }
    Ok(opened)
}

/// Schlüssel, die eine Mail offen mitbringt: die `Autocrypt:`-Kopfzeile des Absenders und
/// angehängte Schlüssel außerhalb verschlüsselter Teile. Vor [`open_message`] aufrufen, dann
/// prüft die Signatur gleich mit dem neuen Schlüssel. `now`: Unix-Sekunden. Liefert je Adresse,
/// was aus dem Schlüssel wurde.
pub fn receive_keys(
    raw: &[u8],
    store: &mut KeyStore,
    policy: KeyOffers,
    now: i64,
) -> Vec<(String, Received)> {
    let data = mime::normalize_crlf(raw);
    let (head, _) = mime::split_head(&data);
    let fields = mime::fields(head);
    let message_id = mime::field(&fields, "message-id").map(|m| m.trim().to_owned());
    let mut out = Vec::new();
    if let Some(header) = Autocrypt::from_message(&data) {
        // Autocrypt Level 1, 2.3: Datum der Mail, höchstens jetzt.
        let date = mime::field(&fields, "date")
            .and_then(mime::parse_date)
            .map_or(now, |d| d.min(now));
        match store.receive_autocrypt(&header, message_id.as_deref(), date, policy) {
            Ok(r) => out.push((header.addr.clone(), r)),
            Err(e) => tracing::debug!(error = %e, "Autocrypt-Schlüssel nicht übernommen"),
        }
    }
    if let Some(sender) = mime::field(&fields, "from").and_then(mime::address_of) {
        for key in discovery::attached_keys(&data) {
            match store.receive_key(
                &sender,
                &key,
                KeySource::Attachment,
                message_id.as_deref(),
                policy,
            ) {
                Ok(r) => out.push((sender.clone(), r)),
                Err(e) => tracing::debug!(error = %e, "Angehängter Schlüssel nicht übernommen"),
            }
        }
    }
    out
}

/// Darf Gossip aus einer Entität mit dieser Signatur zählen: gültig und vom Absender?
fn trusted_for_gossip(s: &SignatureReport) -> bool {
    matches!(s.verdict, Verdict::Valid | Verdict::ValidUnknown) && !s.notes.sender_mismatch
}

fn open_once(
    raw: &[u8],
    store: &mut KeyStore,
    ctx: &OpenContext<'_>,
) -> Result<(Opened, Vec<Autocrypt>)> {
    let data = mime::normalize_crlf(raw);
    let kind = detect::detect(&data);
    let (head, _) = mime::split_head(&data);
    let fields = mime::fields(head);
    let mut walk = Walk {
        store,
        ctx,
        sender: mime::field(&fields, "from").and_then(mime::address_of),
        message_id: mime::field(&fields, "message-id").map(|m| m.trim().to_owned()),
        signatures: Vec::new(),
        encryption: None,
        signed_entity: None,
        gossip: Vec::new(),
    };
    let message = match kind {
        CryptoKind::None => Zeroizing::new(data.clone()),
        CryptoKind::PgpInlineSigned | CryptoKind::PgpInlineEncrypted => walk.inline(&data)?,
        _ => {
            let (outer, entity) = mime::split_message(&data);
            let inner = walk.unwrap(&entity, 0)?;
            Zeroizing::new(mime::join_message(&outer, &inner))
        }
    };
    tracing::debug!(
        ?kind,
        signatures = walk.signatures.len(),
        encrypted = walk.encryption.is_some(),
        "Mail geöffnet"
    );
    let gossip = std::mem::take(&mut walk.gossip);
    Ok((
        Opened {
            kind,
            message,
            signed_entity: walk.signed_entity,
            encryption: walk.encryption,
            signatures: walk.signatures,
        },
        gossip,
    ))
}

/// Eigene Schlüssel, die eine verschlüsselte Mail entschlüsseln könnten (zum Nachfragen nach
/// der Passphrase, bevor [`open_message`] aufgerufen wird). Leer: keiner passt.
pub fn decryption_keys(raw: &[u8], store: &KeyStore) -> Result<Vec<KeyRef>> {
    let data = mime::normalize_crlf(raw);
    match detect::detect(&data) {
        CryptoKind::PgpEncrypted => {
            let (_, entity) = mime::split_message(&data);
            let armored = pgp_encrypted_payload(&entity)?;
            Ok(own_pgp_candidates(store, &openpgp::recipients(&armored)?))
        }
        CryptoKind::PgpInlineEncrypted => {
            let found = find_inline(&data)
                .ok_or_else(|| CryptoError::Malformed("inline PGP not found".into()))?;
            let block = armor_block(&found.text, "PGP MESSAGE")?;
            Ok(own_pgp_candidates(
                store,
                &openpgp::recipients(&found.text[block])?,
            ))
        }
        CryptoKind::SmimeEncrypted => {
            let (_, entity) = mime::split_message(&data);
            let e = mime::entity(&entity);
            let der = mime::decode_transfer(e.body, &e.cte);
            Ok(own_smime_candidates(store, &der)?)
        }
        _ => Ok(Vec::new()),
    }
}

fn own_pgp_candidates(store: &KeyStore, ids: &[String]) -> Vec<KeyRef> {
    let mut own = store.own_pgp_for_recipients(ids);
    if own.is_empty() && ids.iter().any(|i| is_wildcard(i)) {
        own = store
            .own_keys()
            .into_iter()
            .filter(|k| k.key.method == Method::OpenPgp)
            .map(|k| k.key)
            .collect();
    }
    own
}

fn own_smime_candidates(store: &KeyStore, der: &[u8]) -> Result<Vec<KeyRef>> {
    let rids = smime::recipients(der)?;
    Ok(store
        .own_certs()
        .into_iter()
        .filter(|c| rids.iter().any(|r| smime::recipient_matches(r, c)))
        .map(Cert::key_ref)
        .collect())
}

/// Versteckte Empfänger (`--throw-keyids`): Key-ID aus Nullen.
fn is_wildcard(id: &str) -> bool {
    id.chars().all(|c| c == '0')
}

/// Inhalt des zweiten Teils von `multipart/encrypted` (der ASCII-Armor-Block).
fn pgp_encrypted_payload(entity: &[u8]) -> Result<Vec<u8>> {
    let e = mime::entity(entity);
    let boundary = e
        .ctype
        .param("boundary")
        .ok_or_else(|| CryptoError::Malformed("multipart without boundary".into()))?;
    let mp = mime::multipart(e.body, boundary)
        .ok_or_else(|| CryptoError::Malformed("multipart without parts".into()))?;
    let part = mp
        .parts
        .get(1)
        .ok_or_else(|| CryptoError::Malformed("PGP/MIME without encrypted part".into()))?;
    let p = mime::entity(&e.body[part.clone()]);
    Ok(mime::decode_transfer(p.body, &p.cte))
}

/// Der erste ASCII-Armor-Block `-----BEGIN <label>-----` … `-----END <label>-----` (bzw. bei
/// Klarsignaturen bis zum Ende der Signatur).
fn armor_block(text: &[u8], label: &str) -> Result<std::ops::Range<usize>> {
    let begin = format!("-----BEGIN {label}-----");
    let end = if label == "PGP SIGNED MESSAGE" {
        "-----END PGP SIGNATURE-----".to_owned()
    } else {
        format!("-----END {label}-----")
    };
    let start = line_start(text, begin.as_bytes())
        .ok_or_else(|| CryptoError::Malformed("armor block not found".into()))?;
    let stop = mime::find(&text[start..], end.as_bytes())
        .map(|n| start + n + end.len())
        .ok_or_else(|| CryptoError::Malformed("armor block without end".into()))?;
    Ok(start..stop)
}

struct Walk<'s, 'c> {
    store: &'s mut KeyStore,
    ctx: &'c OpenContext<'c>,
    sender: Option<String>,
    message_id: Option<String>,
    signatures: Vec<SignatureReport>,
    encryption: Option<Encryption>,
    signed_entity: Option<Zeroizing<Vec<u8>>>,
    /// `Autocrypt-Gossip:` aus einer verschlüsselten und gültig signierten Schicht.
    gossip: Vec<Autocrypt>,
}

impl Walk<'_, '_> {
    /// Packt eine Entität Schicht für Schicht aus.
    fn unwrap(&mut self, entity: &[u8], depth: usize) -> Result<Zeroizing<Vec<u8>>> {
        let entity = mime::normalize_crlf(entity);
        let kind = detect::detect(&entity);
        if depth >= MAX_LAYERS {
            return Ok(Zeroizing::new(entity));
        }
        match kind {
            CryptoKind::None
            | CryptoKind::PgpInlineSigned
            | CryptoKind::PgpInlineEncrypted
            | CryptoKind::Unsupported
                if depth > 0 =>
            {
                Ok(Zeroizing::new(entity))
            }
            CryptoKind::None => Ok(Zeroizing::new(entity)),
            CryptoKind::Unsupported => {
                let e = mime::entity(&entity);
                Err(CryptoError::Unsupported(format!(
                    "{} ({})",
                    e.ctype.mime,
                    e.ctype
                        .param("protocol")
                        .or(e.ctype.param("smime-type"))
                        .unwrap_or("")
                )))
            }
            CryptoKind::PgpInlineSigned | CryptoKind::PgpInlineEncrypted => self.inline(&entity),
            CryptoKind::PgpSigned => {
                let (signed, sig) = signed_parts(&entity)?;
                let checks = {
                    let store = &*self.store;
                    let lookup = |i: &Issuer| store.pgp_by_issuer(i);
                    openpgp::verify_detached(&sig, &signed, &lookup)?
                };
                let before = self.signatures.len();
                for c in checks {
                    let r = self.eval_pgp(c)?;
                    self.signatures.push(r);
                }
                // Signiert innerhalb der Verschlüsselung (RFC 3156, 6.1): Gossip aus der
                // signierten Entität, wenn die Signatur stimmt. Kopfzeilen außerhalb der
                // Signatur (am `multipart/signed`) zählen nicht.
                if self.encryption.is_some()
                    && self.gossip.is_empty()
                    && self.signatures[before..].iter().any(trusted_for_gossip)
                {
                    self.gossip = Autocrypt::gossip_of(&signed);
                }
                self.signed_entity = Some(Zeroizing::new(signed.clone()));
                self.unwrap(&signed, depth + 1)
            }
            CryptoKind::SmimeSigned => {
                let (signed, der) = signed_parts(&entity)?;
                let check = smime::verify_signed_data(&der, Some(&signed), &self.store.certs())?;
                let r = self.eval_smime(check)?;
                self.signatures.push(r);
                self.signed_entity = Some(Zeroizing::new(signed.clone()));
                self.unwrap(&signed, depth + 1)
            }
            CryptoKind::SmimeOpaqueSigned => {
                let e = mime::entity(&entity);
                let der = mime::decode_transfer(e.body, &e.cte);
                let check = smime::verify_signed_data(&der, None, &self.store.certs())?;
                let content = mime::normalize_crlf(&check.content);
                let r = self.eval_smime(check)?;
                self.signatures.push(r);
                self.signed_entity = Some(Zeroizing::new(content.clone()));
                self.unwrap(&content, depth + 1)
            }
            CryptoKind::PgpEncrypted => {
                let armored = pgp_encrypted_payload(&entity)?;
                let (plain, signed) = self.pgp_decrypt(&armored)?;
                if signed {
                    self.signed_entity = Some(plain.clone());
                    // Gossip nur, wenn die Signatur stimmt und zum Absender gehört.
                    let trusted = self.signatures.last().is_some_and(trusted_for_gossip);
                    if trusted {
                        self.gossip = Autocrypt::gossip_of(&plain);
                    }
                }
                self.unwrap(&plain, depth + 1)
            }
            CryptoKind::SmimeEncrypted => {
                let e = mime::entity(&entity);
                let der = mime::decode_transfer(e.body, &e.cte);
                let plain = self.smime_decrypt(&der)?;
                self.unwrap(&plain, depth + 1)
            }
        }
    }

    /// Inline-PGP im ersten Textteil: entschlüsseln bzw. Klarsignatur prüfen und den Textteil
    /// durch den Klartext ersetzen.
    fn inline(&mut self, data: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        let found = find_inline(data)
            .ok_or_else(|| CryptoError::Malformed("inline PGP not found".into()))?;
        let text = &found.text;
        let (label, encrypted) = if found.encrypted {
            ("PGP MESSAGE", true)
        } else {
            ("PGP SIGNED MESSAGE", false)
        };
        let range = armor_block(text, label)?;
        let block = &text[range.clone()];
        let before = &text[..range.start];
        let after = &text[range.end..];
        let replacement: Zeroizing<Vec<u8>> = if encrypted {
            let (plain, _) = self.pgp_decrypt(block)?;
            // `gpg --clearsign` und dann verschlüsselt: die Klarsignatur liegt im Klartext.
            if line_start(&plain, b"-----BEGIN PGP SIGNED MESSAGE-----").is_some() {
                let inner = armor_block(&plain, "PGP SIGNED MESSAGE")?;
                Zeroizing::new(self.cleartext(&plain[inner])?)
            } else {
                plain
            }
        } else {
            Zeroizing::new(self.cleartext(block)?)
        };
        let mut new_text = Zeroizing::new(Vec::with_capacity(text.len()));
        new_text.extend_from_slice(before);
        new_text.extend_from_slice(&replacement);
        new_text.extend_from_slice(after);
        let new_text = Zeroizing::new(mime::normalize_crlf(&new_text));

        // Den Textteil mit neuem Inhalt (8bit) an derselben Stelle einsetzen.
        let part = &data[found.range.clone()];
        let e = mime::entity(part);
        let mut leaf = Zeroizing::new(Vec::with_capacity(part.len()));
        for f in &e.fields {
            if !f.name.eq_ignore_ascii_case("content-transfer-encoding") {
                leaf.extend_from_slice(f.raw);
                if !f.raw.ends_with(b"\r\n") {
                    leaf.extend_from_slice(b"\r\n");
                }
            }
        }
        leaf.extend_from_slice(b"Content-Transfer-Encoding: 8bit\r\n\r\n");
        leaf.extend_from_slice(&new_text);
        let mut out = Zeroizing::new(Vec::with_capacity(data.len()));
        out.extend_from_slice(&data[..found.range.start]);
        out.extend_from_slice(&leaf);
        out.extend_from_slice(&data[found.range.end..]);
        Ok(out)
    }

    /// Prüft eine Klarsignatur; liefert den angezeigten Text.
    fn cleartext(&mut self, block: &[u8]) -> Result<Vec<u8>> {
        let (shown, checks) = {
            let store = &*self.store;
            let lookup = |i: &Issuer| store.pgp_by_issuer(i);
            openpgp::verify_cleartext(block, &lookup)?
        };
        for c in checks {
            let r = self.eval_pgp(c)?;
            self.signatures.push(r);
        }
        self.signed_entity = Some(Zeroizing::new(shown.clone()));
        Ok(shown)
    }

    /// Entschlüsselt eine OpenPGP-Nachricht; `true`, wenn sie zugleich signiert war.
    fn pgp_decrypt(&mut self, armored: &[u8]) -> Result<(Zeroizing<Vec<u8>>, bool)> {
        let ids = openpgp::recipients(armored)?;
        let issuer = Issuer {
            fingerprints: ids.clone(),
            key_ids: ids.clone(),
        };
        let wildcard = ids.is_empty() || ids.iter().any(|i| is_wildcard(i));
        let usable: Vec<(&KeyRef, &pgp::composed::SignedSecretKey)> = self
            .ctx
            .keys
            .iter()
            .filter_map(|k| match &k.inner {
                Unlocked::OpenPgp(s) => Some((k.key_ref(), s.as_ref())),
                Unlocked::Smime { .. } => None,
            })
            .filter(|(_, s)| wildcard || openpgp::matches_issuer(&s.to_public_key(), &issuer))
            .collect();
        if usable.is_empty() {
            let own = own_pgp_candidates(self.store, &ids);
            return Err(if own.is_empty() {
                CryptoError::NoSecretKey
            } else {
                CryptoError::Locked(own)
            });
        }
        let secrets: Vec<openpgp::Secret<'_>> = usable
            .iter()
            .map(|(_, k)| openpgp::Secret { key: k })
            .collect();
        let (plain, checks, _) = {
            let store = &*self.store;
            let lookup = |i: &Issuer| store.pgp_by_issuer(i);
            openpgp::read_message(armored, &secrets, &lookup)?
        };
        let used = usable
            .iter()
            .find(|(_, s)| openpgp::matches_issuer(&s.to_public_key(), &issuer))
            .or(usable.first())
            .map(|(r, _)| (*r).clone());
        if let Some(key) = used {
            self.encryption = Some(Encryption {
                method: Method::OpenPgp,
                key,
            });
        }
        let signed = !checks.is_empty();
        for c in checks {
            let r = self.eval_pgp(c)?;
            self.signatures.push(r);
        }
        Ok((Zeroizing::new(mime::normalize_crlf(&plain)), signed))
    }

    fn smime_decrypt(&mut self, der: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        let rids = smime::recipients(der)?;
        let usable: Vec<(&Cert, &rsa::RsaPrivateKey, &KeyRef)> = self
            .ctx
            .keys
            .iter()
            .filter_map(|k| match &k.inner {
                Unlocked::Smime { key, cert, .. } => {
                    Some((cert.as_ref(), key.as_ref(), k.key_ref()))
                }
                Unlocked::OpenPgp(_) => None,
            })
            .filter(|(c, _, _)| rids.iter().any(|r| smime::recipient_matches(r, c)))
            .collect();
        let Some((_, _, used)) = usable.first() else {
            let own = own_smime_candidates(self.store, der)?;
            return Err(if own.is_empty() {
                CryptoError::NoSecretKey
            } else {
                CryptoError::Locked(own)
            });
        };
        let used = (*used).clone();
        let pairs: Vec<(&Cert, &rsa::RsaPrivateKey)> =
            usable.iter().map(|(c, k, _)| (*c, *k)).collect();
        let plain = smime::decrypt(der, &pairs)?;
        self.encryption = Some(Encryption {
            method: Method::Smime,
            key: used,
        });
        Ok(Zeroizing::new(mime::normalize_crlf(&plain)))
    }

    /// Bewertet eine OpenPGP-Signatur (Trust on first use).
    fn eval_pgp(&mut self, c: PgpCheck) -> Result<SignatureReport> {
        let now = self.ctx.now;
        let mut report = SignatureReport {
            method: Method::OpenPgp,
            verdict: Verdict::NoPublicKey,
            notes: Notes::default(),
            signer: None,
            signer_id: c.issuer.display(),
            signed_at: c.created,
            detail: None,
        };
        let Some(key) = c.key else {
            return Ok(report);
        };
        let fpr = openpgp::fingerprint_hex(&key.primary_key);
        let has_secret = self.store.has_secret(&KeyRef::openpgp(fpr.clone()));
        let info = openpgp::key_info(&key, has_secret, now);
        report.signer_id = fpr.clone();
        report.notes.expired = info.expired_at(now);
        report.notes.expires_soon = info.expires_soon_at(now);
        report.notes.revoked = info.revoked;
        match c.outcome {
            Outcome::Good => {}
            Outcome::NoKey => {
                report.signer = Some(info);
                return Ok(report);
            }
            Outcome::Bad(d) => {
                report.verdict = Verdict::Invalid;
                report.detail = Some(d);
                report.signer = Some(info);
                return Ok(report);
            }
            Outcome::Unsupported(d) => {
                report.verdict = Verdict::Unsupported;
                report.detail = Some(d);
                report.signer = Some(info);
                return Ok(report);
            }
        }
        match &self.sender {
            Some(sender) if info.has_email(sender) => match self.store.tofu(sender).cloned() {
                // Nur angeboten bzw. ohne Eintrag: Bei „Automatisch übernehmen“ gilt der erste
                // Schlüssel (Trust on first use), sonst bleibt er ein Angebot.
                None if self.ctx.offers == KeyOffers::Accept
                    && !self.store.is_rejected(sender, &fpr) =>
                {
                    let source = self
                        .store
                        .offer_for(sender)
                        .filter(|o| o.fingerprint == fpr)
                        .map_or(KeySource::Signature, |o| o.source);
                    self.store
                        .remember(sender, &fpr, self.message_id.as_deref(), source, now)?;
                    report.notes.first_seen = true;
                }
                None => report.notes.not_accepted = true,
                Some(r) if r.fingerprint == fpr => {
                    report.notes.verified = r.verified;
                    report.notes.first_seen = r.first_message.is_some()
                        && r.first_message.as_deref() == self.message_id.as_deref();
                }
                Some(_) => {
                    tracing::info!(email = %short(sender), "anderer Schlüssel als bisher");
                    report.notes.key_changed = true;
                }
            },
            _ => report.notes.sender_mismatch = true,
        }
        let n = &report.notes;
        report.verdict = if n.first_seen
            || n.not_accepted
            || n.key_changed
            || n.expired
            || n.revoked
            || n.sender_mismatch
        {
            Verdict::ValidUnknown
        } else {
            Verdict::Valid
        };
        report.signer = Some(info);
        Ok(report)
    }

    /// Bewertet eine S/MIME-Signatur (Kette, Gültigkeit, Absender).
    fn eval_smime(&mut self, c: SmimeCheck) -> Result<SignatureReport> {
        let now = self.ctx.now;
        let mut report = SignatureReport {
            method: Method::Smime,
            verdict: Verdict::NoPublicKey,
            notes: Notes::default(),
            signer: None,
            signer_id: c.signer_id.clone(),
            signed_at: c.signing_time,
            detail: None,
        };
        let Some(signer) = c.signer else {
            return Ok(report);
        };
        let fpr = signer.fingerprint();
        let explicitly = self.store.is_trusted(&fpr);
        let mut pool = c.certs.clone();
        pool.extend(self.store.certs());
        let mut anchors: Vec<Cert> = self.ctx.anchors.certs().to_vec();
        anchors.extend(self.store.trusted_certs());
        // Ohne E-Mail-Schutz in der erweiterten Schlüsselverwendung taugt das Zertifikat nicht für
        // S/MIME, auch wenn die Kette stimmt.
        let trusted = explicitly
            || (signer.email_protection() && trust::chain_trusted(&signer, &pool, &anchors, now));
        let has_secret = self.store.has_secret(&KeyRef::smime(fpr.clone()));
        let info = signer.info(has_secret, explicitly);
        report.notes.verified = explicitly;
        report.notes.untrusted_chain = !trusted;
        report.notes.expired = now > signer.not_after();
        report.notes.not_yet_valid = now < signer.not_before();
        report.notes.expires_soon = info.expires_soon_at(now);
        report.notes.sender_mismatch = !self.sender.as_ref().is_some_and(|s| info.has_email(s));
        match c.outcome {
            Outcome::Good => {
                self.store.remember_cert(&signer)?;
                let n = &report.notes;
                report.verdict =
                    if n.untrusted_chain || n.expired || n.not_yet_valid || n.sender_mismatch {
                        Verdict::ValidUnknown
                    } else {
                        Verdict::Valid
                    };
            }
            Outcome::NoKey => {}
            Outcome::Bad(d) => {
                report.verdict = Verdict::Invalid;
                report.detail = Some(d);
            }
            Outcome::Unsupported(d) => {
                report.verdict = Verdict::Unsupported;
                report.detail = Some(d);
            }
        }
        report.signer = Some(info);
        Ok(report)
    }
}

/// Teile von `multipart/signed`: signierte Bytes und dekodierte Signatur.
fn signed_parts(entity: &[u8]) -> Result<(Vec<u8>, Vec<u8>)> {
    let e = mime::entity(entity);
    let boundary = e
        .ctype
        .param("boundary")
        .ok_or_else(|| CryptoError::Malformed("multipart without boundary".into()))?;
    let mp = mime::multipart(e.body, boundary)
        .ok_or_else(|| CryptoError::Malformed("multipart without parts".into()))?;
    if mp.parts.len() != 2 {
        return Err(CryptoError::Malformed(format!(
            "multipart/signed with {} parts",
            mp.parts.len()
        )));
    }
    let signed = e.body[mp.parts[0].clone()].to_vec();
    let sig = mime::entity(&e.body[mp.parts[1].clone()]);
    Ok((signed, mime::decode_transfer(sig.body, &sig.cte)))
}
