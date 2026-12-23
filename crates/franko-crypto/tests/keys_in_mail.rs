//! Schlüssel in Mails (ADR 0023): Autocrypt schreiben und lesen, Angebote, Gossip, Anhänge,
//! geschützte Kopfzeilen.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use franko_core::settings::KeyOffers;
use franko_crypto::{
    Autocrypt, KdfStrength, KeyInfo, KeySource, KeyStore, MAX_HEADER_KEY_SIZE, MAX_KEY_SIZE,
    Method, OpenContext, Protection, Received, TrustAnchors, UnlockedKey, Verdict, mime,
    open_message, protect_entity, protect_message, receive_keys,
};

struct Person {
    dir: TempDir,
    store: KeyStore,
    info: KeyInfo,
    email: &'static str,
}

fn person(email: &'static str) -> Person {
    let dir = TempDir::new(email.split('@').next().unwrap_or("person"));
    let mut store = common::store(&dir);
    let info = store
        .generate_openpgp("Test", email, &pw("geheim"))
        .unwrap();
    Person {
        dir,
        store,
        info,
        email,
    }
}

impl Person {
    fn public(&self) -> Vec<u8> {
        self.store
            .export_openpgp_public(&self.info.key)
            .unwrap()
            .into_bytes()
    }

    /// Den öffentlichen Schlüssel von `other` bewusst importieren (angenommen).
    fn knows(&mut self, other: &Person) {
        self.store.import_openpgp(&other.public()).unwrap();
    }

    fn with_autocrypt(&self, raw: &[u8], prefer: bool) -> Vec<u8> {
        let a = self
            .store
            .autocrypt_for(&self.info.key, self.email, prefer)
            .unwrap();
        mime::add_header(raw, "Autocrypt", &a.to_value())
    }

    fn unlocked(&self) -> UnlockedKey {
        unlock(&self.store, &self.info)
    }
}

fn mail(from: &str, to: &str, id: &str) -> Vec<u8> {
    format!(
        "From: Test <{from}>\r\nTo: {to}\r\nSubject: Geheimes Treffen\r\nDate: Fri, 15 Jan 2027 08:00:00 +0000\r\nMessage-ID: <{id}@example.org>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nHallo\r\n"
    )
    .into_bytes()
}

fn ctx<'a>(
    keys: &'a [&'a UnlockedKey],
    anchors: &'a TrustAnchors,
    offers: KeyOffers,
) -> OpenContext<'a> {
    OpenContext {
        keys,
        anchors,
        now: NOW,
        offers,
    }
}

#[test]
fn autocrypt_header_is_small_and_parses_back() {
    let anna = person("anna@example.org");
    let raw = anna.with_autocrypt(&mail(anna.email, "bob@example.org", "a0"), true);
    let text = String::from_utf8(raw.clone()).unwrap();
    assert!(text.lines().all(|l| l.len() <= 78), "{text}");
    let header = Autocrypt::from_message(&raw).unwrap();
    assert_eq!(header.addr, "anna@example.org");
    assert!(header.prefer_encrypt);
    // Ed25519/Cv25519, eine User-ID, je eine Signatur: deutlich unter 1 KB.
    assert!(header.keydata.len() < 1024, "{}", header.keydata.len());
}

#[test]
fn autocrypt_key_is_offered_then_accepted() {
    let anna = person("anna@example.org");
    let mut bob = person("bob@example.org");
    let raw = anna.with_autocrypt(&mail(anna.email, bob.email, "a1"), true);
    let r = receive_keys(&raw, &mut bob.store, KeyOffers::Ask, NOW);
    assert_eq!(r, vec![("anna@example.org".to_owned(), Received::Offered)]);
    let offer = bob.store.offer_for("Anna@example.org").unwrap().clone();
    assert_eq!(offer.fingerprint, anna.info.key.fingerprint);
    assert_eq!(offer.source, KeySource::Autocrypt);
    assert_eq!(offer.message_id.as_deref(), Some("<a1@example.org>"));
    // Nur angeboten: kein Verschlüsseln, der Autocrypt-Wunsch zählt noch nicht.
    assert!(bob.store.find_for(Method::OpenPgp, anna.email).is_none());
    assert!(!bob.store.prefers_encryption(anna.email));
    assert!(bob.store.is_offered_only(&anna.info.key));
    // Dieselbe Mail noch einmal: weiter ein Angebot.
    assert_eq!(
        receive_keys(&raw, &mut bob.store, KeyOffers::Ask, NOW)[0].1,
        Received::Offered
    );
    assert_eq!(bob.store.offers().len(), 1);
    // Angebote überstehen einen Neustart.
    let reopened = KeyStore::open_with(bob.dir.path(), KdfStrength::Weak).unwrap();
    assert_eq!(reopened.offers(), bob.store.offers());

    bob.store
        .accept_offer(anna.email, &offer.fingerprint)
        .unwrap();
    assert!(bob.store.offer_for(anna.email).is_none());
    assert!(bob.store.find_for(Method::OpenPgp, anna.email).is_some());
    assert!(bob.store.prefers_encryption(anna.email));
    assert!(!bob.store.is_offered_only(&anna.info.key));
    let record = bob.store.tofu(anna.email).unwrap();
    assert_eq!(record.source, KeySource::Autocrypt);
    assert!(record.first_message.is_none());
    // Kommt der Schlüssel wieder, wird er nur aktualisiert.
    assert_eq!(
        receive_keys(&raw, &mut bob.store, KeyOffers::Ask, NOW)[0].1,
        Received::Updated
    );
}

#[test]
fn rejected_offer_stays_away_until_undo() {
    let anna = person("anna@example.org");
    let mut bob = person("bob@example.org");
    let raw = anna.with_autocrypt(&mail(anna.email, bob.email, "a2"), false);
    receive_keys(&raw, &mut bob.store, KeyOffers::Ask, NOW);
    let fpr = anna.info.key.fingerprint.clone();
    bob.store.reject_offer(anna.email, &fpr).unwrap();
    assert!(bob.store.offer_for(anna.email).is_none());
    assert!(bob.store.is_rejected(anna.email, &fpr));
    assert!(bob.store.is_offered_only(&anna.info.key));
    // Auch „Automatisch übernehmen“ holt einen abgelehnten Schlüssel nicht zurück.
    assert_eq!(
        receive_keys(&raw, &mut bob.store, KeyOffers::Accept, NOW)[0].1,
        Received::Nothing
    );
    bob.store.restore_offer(anna.email, &fpr).unwrap();
    assert_eq!(bob.store.offer_for(anna.email).unwrap().fingerprint, fpr);
    assert!(!bob.store.is_rejected(anna.email, &fpr));
    // Wer den Schlüssel löscht, löscht das Angebot mit.
    bob.store.delete(&anna.info.key).unwrap();
    assert!(bob.store.offers().is_empty());
}

#[test]
fn policy_accept_takes_the_first_key_and_never_stores_nothing() {
    let anna = person("anna@example.org");
    let mut bob = person("bob@example.org");
    let mut carol = person("carol@example.org");
    let raw = anna.with_autocrypt(
        &mail(anna.email, "bob@example.org, carol@example.org", "a3"),
        false,
    );
    assert_eq!(
        receive_keys(&raw, &mut bob.store, KeyOffers::Accept, NOW)[0].1,
        Received::Accepted
    );
    assert!(bob.store.find_for(Method::OpenPgp, anna.email).is_some());
    assert_eq!(
        bob.store.tofu(anna.email).unwrap().first_message.as_deref(),
        Some("<a3@example.org>")
    );
    assert_eq!(
        receive_keys(&raw, &mut carol.store, KeyOffers::Never, NOW)[0].1,
        Received::Nothing
    );
    assert!(carol.store.list().iter().all(|k| k.key != anna.info.key));
    assert!(carol.store.offers().is_empty());
}

#[test]
fn another_key_for_a_known_address_is_only_offered() {
    let anna = person("anna@example.org");
    let anna_new = person("anna@example.org");
    let mut bob = person("bob@example.org");
    bob.knows(&anna);
    let raw = anna_new.with_autocrypt(&mail(anna.email, bob.email, "neu"), false);
    assert_eq!(
        receive_keys(&raw, &mut bob.store, KeyOffers::Accept, NOW)[0].1,
        Received::Offered
    );
    assert_eq!(
        bob.store.find_for(Method::OpenPgp, anna.email).unwrap().key,
        anna.info.key
    );
    assert_eq!(
        bob.store.offer_for(anna.email).unwrap().fingerprint,
        anna_new.info.key.fingerprint
    );
    // Gossip bietet für eine Adresse mit angenommenem Schlüssel gar nichts an.
    let mut carol = person("carol@example.org");
    carol.knows(&anna);
    let new_public = anna_new.public();
    assert_eq!(
        carol
            .store
            .receive_key(
                anna.email,
                &new_public,
                KeySource::Gossip,
                None,
                KeyOffers::Ask
            )
            .unwrap(),
        Received::Nothing
    );
    // Eigene Schlüssel ändert niemand von außen.
    let own = bob.public();
    assert_eq!(
        bob.store
            .receive_key(
                bob.email,
                &own,
                KeySource::Attachment,
                None,
                KeyOffers::Accept
            )
            .unwrap(),
        Received::Nothing
    );
}

#[test]
fn older_autocrypt_header_does_not_change_the_wish() {
    let anna = person("anna@example.org");
    let mut bob = person("bob@example.org");
    bob.knows(&anna);
    let header = |prefer| {
        anna.store
            .autocrypt_for(&anna.info.key, anna.email, prefer)
            .unwrap()
    };
    let ask = KeyOffers::Ask;
    bob.store
        .receive_autocrypt(&header(true), None, 200, ask)
        .unwrap();
    assert!(bob.store.prefers_encryption(anna.email));
    bob.store
        .receive_autocrypt(&header(false), None, 100, ask)
        .unwrap();
    assert!(bob.store.prefers_encryption(anna.email));
    bob.store
        .receive_autocrypt(&header(false), None, 300, ask)
        .unwrap();
    assert!(!bob.store.prefers_encryption(anna.email));
}

#[test]
fn signature_with_offered_key_is_yellow_until_accepted() {
    let anna = person("anna@example.org");
    let mut bob = person("bob@example.org");
    let key = anna.unlocked();
    let raw = anna.with_autocrypt(&mail(anna.email, bob.email, "s1"), false);
    let signed = protect_message(
        &raw,
        &anna.store,
        &Protection::new(Method::OpenPgp, Some(&key), None, None),
    )
    .unwrap();
    let anchors = TrustAnchors::empty();
    receive_keys(&signed, &mut bob.store, KeyOffers::Ask, NOW);
    let opened =
        open_message(&signed, &mut bob.store, &ctx(&[], &anchors, KeyOffers::Ask)).unwrap();
    let sig = &opened.signatures[0];
    assert_eq!(sig.verdict, Verdict::ValidUnknown);
    assert!(sig.notes.not_accepted && !sig.notes.first_seen);
    assert!(bob.store.tofu(anna.email).is_none());

    bob.store
        .accept_offer(anna.email, &anna.info.key.fingerprint)
        .unwrap();
    let opened =
        open_message(&signed, &mut bob.store, &ctx(&[], &anchors, KeyOffers::Ask)).unwrap();
    assert_eq!(opened.verdict(), Some(Verdict::Valid));

    // „Automatisch übernehmen“: Der erste Schlüssel gilt, die erste Mail ist neu (gelb).
    let mut carol = person("carol@example.org");
    receive_keys(&signed, &mut carol.store, KeyOffers::Accept, NOW);
    let opened = open_message(
        &signed,
        &mut carol.store,
        &ctx(&[], &anchors, KeyOffers::Accept),
    )
    .unwrap();
    let sig = &opened.signatures[0];
    assert!(sig.notes.first_seen && !sig.notes.not_accepted);
}

#[test]
fn encrypted_mail_hides_subject_and_carries_gossip() {
    let mut anna = person("anna@example.org");
    let mut bob = person("bob@example.org");
    let carol = person("carol@example.org");
    anna.knows(&bob);
    anna.knows(&carol);
    bob.knows(&anna);
    let key = anna.unlocked();
    let rcpts = vec!["bob@example.org".to_owned(), "carol@example.org".to_owned()];
    let p = Protection {
        protect_headers: true,
        gossip: true,
        ..Protection::new(Method::OpenPgp, Some(&key), Some(&rcpts), None)
    };
    let raw = mail(
        anna.email,
        "bob@example.org, Carol <carol@example.org>",
        "e1",
    );
    let sent = protect_message(&raw, &anna.store, &p).unwrap();
    let text = String::from_utf8_lossy(&sent).into_owned();
    assert!(text.contains("Subject: [...]\r\n"), "{text}");
    assert!(!text.contains("Geheimes Treffen"), "{text}");
    assert!(!text.contains("Autocrypt-Gossip"), "{text}");

    // Bob liest den Betreff von innen und bekommt Carols Schlüssel angeboten.
    let bob_key = bob.unlocked();
    let keys = [&bob_key];
    let anchors = TrustAnchors::empty();
    let opened =
        open_message(&sent, &mut bob.store, &ctx(&keys, &anchors, KeyOffers::Ask)).unwrap();
    assert!(contains(&opened.message, "Subject: Geheimes Treffen"));
    assert!(!contains(&opened.message, "[...]"));
    assert_eq!(opened.verdict(), Some(Verdict::Valid));
    let inner = opened.signed_entity.as_ref().unwrap();
    assert!(contains(inner, "Autocrypt-Gossip: addr=carol@example.org;"));
    assert!(contains(inner, "HP-Outer: Subject: [...]"));
    let offer = bob.store.offer_for(carol.email).unwrap();
    assert_eq!(offer.source, KeySource::Gossip);
    assert_eq!(offer.fingerprint, carol.info.key.fingerprint);
    assert!(bob.store.offer_for(anna.email).is_none());

    // An eine Person: kein Gossip, ohne Kopfzeilenschutz bleibt der Betreff außen.
    let one = vec!["bob@example.org".to_owned()];
    let p = Protection {
        gossip: true,
        ..Protection::new(Method::OpenPgp, Some(&key), Some(&one), None)
    };
    let sent = protect_message(&mail(anna.email, bob.email, "e2"), &anna.store, &p).unwrap();
    assert!(contains(&sent, "Subject: Geheimes Treffen"));
    let opened =
        open_message(&sent, &mut bob.store, &ctx(&keys, &anchors, KeyOffers::Ask)).unwrap();
    assert!(!contains(
        opened.signed_entity.as_ref().unwrap(),
        "Autocrypt-Gossip"
    ));
}

#[test]
fn attached_key_of_the_sender_is_offered() {
    let anna = person("anna@example.org");
    let mut bob = person("bob@example.org");
    let armored = String::from_utf8(anna.public()).unwrap();
    let id = anna.store.openpgp_key_id(&anna.info.key).unwrap();
    let raw = format!(
        "From: Anna <anna@example.org>\r\nTo: bob@example.org\r\nSubject: Schluessel\r\nMessage-ID: <k1@example.org>\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nAnbei\r\n--b\r\nContent-Type: application/pgp-keys; name=\"OpenPGP_0x{id}.asc\"\r\n\r\n{armored}\r\n--b--\r\n"
    );
    assert_eq!(
        receive_keys(raw.as_bytes(), &mut bob.store, KeyOffers::Ask, NOW),
        vec![("anna@example.org".to_owned(), Received::Offered)]
    );
    assert_eq!(
        bob.store.offer_for(anna.email).unwrap().source,
        KeySource::Attachment
    );
    // Der Schlüssel eines Dritten gehört nicht dem Absender.
    let carol = person("carol@example.org");
    let raw = raw.replace(&armored, &String::from_utf8(carol.public()).unwrap());
    let mut dave = person("dave@example.org");
    assert_eq!(
        receive_keys(raw.as_bytes(), &mut dave.store, KeyOffers::Ask, NOW),
        vec![("anna@example.org".to_owned(), Received::Nothing)]
    );
    assert!(dave.store.offers().is_empty());
}

#[test]
fn gossip_counts_once_the_attached_sender_key_verifies_the_signature() {
    let mut anna = person("anna@example.org");
    let mut bob = person("bob@example.org");
    let carol = person("carol@example.org");
    anna.knows(&bob);
    anna.knows(&carol);
    // Bob kennt Anna noch nicht; ihr Schlüssel liegt verschlüsselt als Anhang bei.
    let armored = String::from_utf8(anna.public()).unwrap();
    let raw = format!(
        "From: Anna <anna@example.org>\r\nTo: bob@example.org, carol@example.org\r\n\
         Subject: Mit Schluessel\r\nMessage-ID: <ga1@example.org>\r\n\
         Content-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\n\
         Anbei\r\n--b\r\nContent-Type: application/pgp-keys; name=\"anna.asc\"\r\n\r\n\
         {armored}\r\n--b--\r\n"
    );
    let key = anna.unlocked();
    let rcpts = vec!["bob@example.org".to_owned(), "carol@example.org".to_owned()];
    let p = Protection {
        gossip: true,
        ..Protection::new(Method::OpenPgp, Some(&key), Some(&rcpts), None)
    };
    let sent = protect_message(raw.as_bytes(), &anna.store, &p).unwrap();
    let bob_key = bob.unlocked();
    let keys = [&bob_key];
    let anchors = TrustAnchors::empty();
    let opened =
        open_message(&sent, &mut bob.store, &ctx(&keys, &anchors, KeyOffers::Ask)).unwrap();
    assert_ne!(
        opened.verdict(),
        Some(Verdict::NoPublicKey),
        "zweiter Durchgang prüft"
    );
    assert_eq!(
        bob.store.offer_for(anna.email).unwrap().source,
        KeySource::Attachment
    );
    let offer = bob.store.offer_for(carol.email).expect("Gossip angeboten");
    assert_eq!(offer.source, KeySource::Gossip);
    assert_eq!(offer.fingerprint, carol.info.key.fingerprint);
}

/// Signiert und dann verschlüsselt als zwei Schichten (RFC 3156, 6.1): `multipart/signed` im
/// verschlüsselten Teil.
#[test]
fn gossip_inside_a_signed_part_within_encryption_counts() {
    let mut anna = person("anna@example.org");
    let mut bob = person("bob@example.org");
    let carol = person("carol@example.org");
    anna.knows(&bob);
    anna.knows(&carol);
    bob.knows(&anna);
    let gossip = anna
        .store
        .gossip_for(carol.email)
        .unwrap()
        .to_gossip_value();
    let key = anna.unlocked();
    let rcpts = vec!["bob@example.org".to_owned(), "carol@example.org".to_owned()];
    let outer = b"From: Anna <anna@example.org>\r\nTo: bob@example.org, carol@example.org\r\n\
        Subject: Zwei Schichten\r\nMessage-ID: <gs1@example.org>\r\n";
    let build = |entity: &[u8], gossip_outside: bool| {
        let signed = protect_entity(
            entity,
            &anna.store,
            &Protection::new(Method::OpenPgp, Some(&key), None, None),
        )
        .unwrap();
        let signed = if gossip_outside {
            [
                format!("Autocrypt-Gossip: {gossip}\r\n").into_bytes(),
                signed,
            ]
            .concat()
        } else {
            signed
        };
        let encrypted = protect_entity(
            &signed,
            &anna.store,
            &Protection::new(Method::OpenPgp, None, Some(&rcpts), Some(&anna.info.key)),
        )
        .unwrap();
        mime::join_message(outer, &encrypted)
    };
    let bob_key = bob.unlocked();
    let keys = [&bob_key];
    let anchors = TrustAnchors::empty();

    // Gossip am `multipart/signed`, außerhalb der Signatur: zählt nicht.
    let plain = b"Content-Type: text/plain; charset=utf-8\r\n\r\nHallo\r\n";
    let sent = build(plain, true);
    let opened =
        open_message(&sent, &mut bob.store, &ctx(&keys, &anchors, KeyOffers::Ask)).unwrap();
    assert_eq!(opened.verdict(), Some(Verdict::Valid));
    assert!(opened.encryption.is_some());
    assert!(bob.store.offer_for(carol.email).is_none(), "nicht signiert");

    // In der signierten Entität: zählt.
    let inner = format!(
        "Content-Type: text/plain; charset=utf-8\r\nAutocrypt-Gossip: {gossip}\r\n\r\nHallo\r\n"
    );
    let sent = build(inner.as_bytes(), false);
    let opened =
        open_message(&sent, &mut bob.store, &ctx(&keys, &anchors, KeyOffers::Ask)).unwrap();
    assert_eq!(opened.verdict(), Some(Verdict::Valid));
    let offer = bob.store.offer_for(carol.email).expect("Gossip angeboten");
    assert_eq!(offer.source, KeySource::Gossip);
    assert_eq!(offer.fingerprint, carol.info.key.fingerprint);
}

#[test]
fn gossip_needs_a_valid_signature() {
    let mut anna = person("anna@example.org");
    let mut bob = person("bob@example.org");
    let carol = person("carol@example.org");
    anna.knows(&bob);
    anna.knows(&carol);
    let rcpts = vec!["bob@example.org".to_owned(), "carol@example.org".to_owned()];
    assert!(
        anna.store.gossip_for(carol.email).is_some(),
        "Gossip geht mit"
    );
    // Verschlüsselt, aber nicht signiert: Gossip steht drin, zählt aber nicht.
    let p = Protection {
        gossip: true,
        ..Protection::new(Method::OpenPgp, None, Some(&rcpts), Some(&anna.info.key))
    };
    let raw = mail(anna.email, "bob@example.org, carol@example.org", "g1");
    let sent = protect_message(&raw, &anna.store, &p).unwrap();
    let bob_key = bob.unlocked();
    let keys = [&bob_key];
    let anchors = TrustAnchors::empty();
    let opened =
        open_message(&sent, &mut bob.store, &ctx(&keys, &anchors, KeyOffers::Ask)).unwrap();
    assert!(contains(&opened.message, "Hallo"));
    assert!(opened.signatures.is_empty());
    assert!(bob.store.offer_for(carol.email).is_none());
    assert!(bob.store.offers().is_empty());
}

#[test]
fn oversized_keys_are_refused() {
    let anna = person("anna@example.org");
    let mut bob = person("bob@example.org");
    // Autocrypt-Kopfzeile über 32 KB.
    let mut header = anna
        .store
        .autocrypt_for(&anna.info.key, anna.email, false)
        .unwrap();
    header.keydata.resize(MAX_HEADER_KEY_SIZE + 1, 0);
    let err = bob
        .store
        .receive_autocrypt(&header, None, NOW, KeyOffers::Ask)
        .unwrap_err();
    assert!(err.to_string().contains("too large"), "{err}");
    // Angehängter Schlüssel über 256 KB (sonst gültig).
    let mut big = anna.public();
    big.resize(MAX_KEY_SIZE + 1, b'\n');
    let err = bob
        .store
        .receive_key(
            anna.email,
            &big,
            KeySource::Attachment,
            None,
            KeyOffers::Ask,
        )
        .unwrap_err();
    assert!(err.to_string().contains("too large"), "{err}");
    assert!(bob.store.offers().is_empty());
    assert!(bob.store.tofu(anna.email).is_none());
    // Gleicher Schlüssel in normaler Größe: angeboten.
    assert_eq!(
        bob.store
            .receive_key(
                anna.email,
                &anna.public(),
                KeySource::Attachment,
                None,
                KeyOffers::Ask
            )
            .unwrap(),
        Received::Offered
    );
}

#[test]
fn state_from_0_10_keeps_keys_accepted() {
    let anna = person("anna@example.org");
    let dir = TempDir::new("state-010");
    {
        let mut store = common::store(&dir);
        store.import_openpgp(&anna.public()).unwrap();
    }
    // `state.toml`, wie Franko 0.10 sie schrieb: nur TOFU-Einträge, Autocrypt ohne Nachfrage.
    std::fs::write(
        dir.path().join("state.toml"),
        format!(
            "trusted = []\n\n[[tofu]]\nemail = \"anna@example.org\"\nfingerprint = \"{}\"\n\
             first_seen = 1797000000\nsource = \"autocrypt\"\n",
            anna.info.key.fingerprint
        ),
    )
    .unwrap();
    let store = common::store(&dir);
    let tofu = store.tofu(anna.email).expect("weiter angenommen");
    assert_eq!(tofu.source, KeySource::Autocrypt);
    assert!(store.missing_for(Method::OpenPgp, &[anna.email]).is_empty());
    assert!(store.offers().is_empty());
    assert!(!store.is_offered_only(&anna.info.key));
}

/// Aufbau wie bei Thunderbird: `multipart/mixed` mit Text, dazu der Schlüssel als
/// `OpenPGP_0x….asc`, quoted-printable, mit `Content-Description`.
#[test]
fn attached_key_in_thunderbird_layout_is_offered() {
    let anna = person("anna@example.org");
    let mut bob = person("bob@example.org");
    let armored = String::from_utf8(anna.public()).unwrap();
    let qp = armored.replace('=', "=3D").replace('\n', "\r\n");
    let id = anna.store.openpgp_key_id(&anna.info.key).unwrap();
    let raw = format!(
        "From: Anna <anna@example.org>\r\nTo: bob@example.org\r\nSubject: Hallo\r\n\
         Message-ID: <tb1@example.org>\r\nMIME-Version: 1.0\r\nUser-Agent: Mozilla Thunderbird\r\n\
         Content-Language: de-DE\r\n\
         Content-Type: multipart/mixed; boundary=\"------------tb0123456789\"\r\n\r\n\
         This is a multi-part message in MIME format.\r\n\
         --------------tb0123456789\r\n\
         Content-Type: text/plain; charset=UTF-8; format=flowed\r\n\
         Content-Transfer-Encoding: 7bit\r\n\r\nHallo Bob\r\n\r\n\
         --------------tb0123456789\r\n\
         Content-Type: application/pgp-keys; name=\"OpenPGP_0x{id}.asc\"\r\n\
         Content-Disposition: attachment; filename=\"OpenPGP_0x{id}.asc\"\r\n\
         Content-Description: OpenPGP public key\r\n\
         Content-Transfer-Encoding: quoted-printable\r\n\r\n{qp}\r\n\
         --------------tb0123456789--\r\n"
    );
    assert_eq!(
        receive_keys(raw.as_bytes(), &mut bob.store, KeyOffers::Ask, NOW),
        vec![("anna@example.org".to_owned(), Received::Offered)]
    );
    let offer = bob.store.offer_for(anna.email).unwrap();
    assert_eq!(offer.fingerprint, anna.info.key.fingerprint);
    assert_eq!(offer.source, KeySource::Attachment);
}

#[test]
fn update_of_the_same_key_is_merged_without_asking() {
    let mut bob = person("bob@example.org");
    let email = "update@example.org";
    let info = |store: &KeyStore| {
        store
            .list()
            .into_iter()
            .find(|k| k.emails.iter().any(|e| e == email))
            .unwrap()
    };
    bob.store
        .import_openpgp(&fixture("pgp-update-v1.pub.asc"))
        .unwrap();
    let before = info(&bob.store);
    assert!(before.expires.is_some());

    // Verlängert: kommt mit einer Mail und wird ohne Nachfrage zusammengeführt.
    let update = |bob: &mut Person, name: &str| {
        bob.store
            .receive_key(
                email,
                &fixture(name),
                KeySource::Attachment,
                None,
                KeyOffers::Ask,
            )
            .unwrap()
    };
    assert_eq!(update(&mut bob, "pgp-update-v2.pub.asc"), Received::Updated);
    let after = info(&bob.store);
    assert_eq!(after.key, before.key);
    assert!(after.expires > before.expires, "{after:?}");
    assert!(bob.store.offers().is_empty());
    assert!(bob.store.missing_for(Method::OpenPgp, &[email]).is_empty());

    // Widerrufen: ebenso; danach verschlüsselt Franko nicht mehr an ihn.
    assert_eq!(
        update(&mut bob, "pgp-update-revoked.pub.asc"),
        Received::Updated
    );
    assert!(info(&bob.store).revoked);
    assert!(bob.store.offers().is_empty());
    assert_eq!(
        bob.store.missing_for(Method::OpenPgp, &[email]),
        vec![email.to_owned()]
    );
    // Die ältere Fassung macht den Widerruf nicht rückgängig.
    assert_eq!(update(&mut bob, "pgp-update-v1.pub.asc"), Received::Updated);
    assert!(info(&bob.store).revoked);
}
