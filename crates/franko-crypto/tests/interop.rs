//! Mails von GnuPG und OpenSSL lesen (Fixtures aus `make-fixtures.sh`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use franko_crypto::{
    Autocrypt, CryptoError, CryptoKind, KeyRef, Method, OpenContext, Seal, TrustAnchors, Verdict,
    decryption_keys, detect, open_message,
};

const ENTITY: &[u8] = b"Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nHallo Franko,\r\nGr=C3=BC=C3=9Fe aus GnuPG und OpenSSL.\r\n";

fn ctx<'a>(
    keys: &'a [&'a franko_crypto::UnlockedKey],
    anchors: &'a TrustAnchors,
) -> OpenContext<'a> {
    OpenContext {
        keys,
        anchors,
        now: NOW,
        offers: franko_core::settings::KeyOffers::Ask,
    }
}

// ------------------------------------------------------------------------------------------------
// Erkennen

#[test]
fn detects_all_fixture_kinds() {
    let cases = [
        ("pgp-signed-ed.eml", CryptoKind::PgpSigned),
        ("pgp-encrypted-ed.eml", CryptoKind::PgpEncrypted),
        ("pgp-inline-signed.eml", CryptoKind::PgpInlineSigned),
        ("pgp-inline-encrypted.eml", CryptoKind::PgpInlineEncrypted),
        ("smime-signed.eml", CryptoKind::SmimeSigned),
        ("smime-signed-opaque.eml", CryptoKind::SmimeOpaqueSigned),
        ("smime-enveloped.eml", CryptoKind::SmimeEncrypted),
    ];
    for (name, kind) in cases {
        assert_eq!(detect(&fixture(name)), kind, "{name}");
    }
    assert_eq!(
        detect(b"From: a@b.org\r\nContent-Type: text/plain\r\n\r\nHallo"),
        CryptoKind::None
    );
}

// ------------------------------------------------------------------------------------------------
// OpenPGP: Signaturen

#[test]
fn gnupg_signatures_verify() {
    let dir = TempDir::new("pgp-verify");
    let mut store = store(&dir);
    store.import_openpgp(&fixture("pgp-ed.pub.asc")).unwrap();
    // Binär exportiert (wie aus WKD/Autocrypt).
    store.import_openpgp(&fixture("pgp-rsa.pub.gpg")).unwrap();
    let anchors = TrustAnchors::empty();
    for (name, algorithm) in [
        ("pgp-signed-ed.eml", "Ed25519/Cv25519"),
        ("pgp-signed-rsa.eml", "RSA 3072"),
    ] {
        let opened = open_message(&fixture(name), &mut store, &ctx(&[], &anchors)).unwrap();
        assert_eq!(opened.kind, CryptoKind::PgpSigned);
        assert_eq!(opened.verdict(), Some(Verdict::Valid), "{name}");
        assert_eq!(opened.seal(), Some(Seal::Green));
        let sig = &opened.signatures[0];
        assert_eq!(sig.method, Method::OpenPgp);
        let signer = sig.signer.as_ref().unwrap();
        assert_eq!(signer.algorithm, algorithm);
        assert_eq!(sig.signer_id, signer.key.fingerprint);
        assert!(sig.signed_at.is_some());
        assert_eq!(
            opened.signed_entity.as_deref().map(Vec::as_slice),
            Some(ENTITY)
        );
        assert!(contains(&opened.message, "Subject: PGP/MIME signiert"));
        assert!(contains(&opened.message, "Hallo Franko,"));
        assert!(opened.encryption.is_none());
    }
}

#[test]
fn tampered_pgp_mail_is_invalid_but_readable() {
    let dir = TempDir::new("pgp-tampered");
    let mut store = store(&dir);
    store.import_openpgp(&fixture("pgp-ed.pub.asc")).unwrap();
    let anchors = TrustAnchors::empty();
    let opened = open_message(
        &fixture("pgp-signed-ed-tampered.eml"),
        &mut store,
        &ctx(&[], &anchors),
    )
    .unwrap();
    assert_eq!(opened.verdict(), Some(Verdict::Invalid));
    assert_eq!(opened.seal(), Some(Seal::Red));
    assert!(opened.signatures[0].detail.is_some());
    // Der Inhalt wird trotzdem gezeigt.
    assert!(contains(opened.signed_entity.as_ref().unwrap(), "Frank0,"));
    assert!(contains(&opened.message, "Frank0,"));
}

#[test]
fn unknown_signer_has_no_public_key() {
    let dir = TempDir::new("pgp-nokey");
    let mut store = store(&dir);
    let anchors = TrustAnchors::empty();
    let opened = open_message(
        &fixture("pgp-signed-ed.eml"),
        &mut store,
        &ctx(&[], &anchors),
    )
    .unwrap();
    let sig = &opened.signatures[0];
    assert_eq!(sig.verdict, Verdict::NoPublicKey);
    assert_eq!(sig.verdict.seal(), Seal::Yellow);
    assert!(sig.signer.is_none());
    assert!(!sig.signer_id.is_empty());
}

#[test]
fn tofu_first_seen_then_known_then_changed() {
    let dir = TempDir::new("pgp-tofu");
    let mut store = store(&dir);
    let anchors = TrustAnchors::empty();
    // Schlüssel aus einer Autocrypt-Kopfzeile der ersten Mail.
    use base64::Engine as _;
    let keydata = base64::engine::general_purpose::STANDARD.encode(fixture("pgp-ed.pub.gpg"));
    let header = Autocrypt::parse(&format!(
        "addr=ed@example.org; prefer-encrypt=mutual; keydata={keydata}"
    ))
    .unwrap();
    // „Automatisch übernehmen“: der erste Schlüssel gilt (Trust on first use).
    let received = store
        .receive_autocrypt(
            &header,
            Some("<pgp-signed-ed@example.org>"),
            NOW,
            franko_core::settings::KeyOffers::Accept,
        )
        .unwrap();
    assert_eq!(received, franko_crypto::Received::Accepted);
    let info = store.find_for(Method::OpenPgp, "ed@example.org").unwrap();
    assert!(info.has_email("ed@example.org"));
    assert!(store.prefers_encryption("ed@example.org"));

    // Erste Mail: gültig, aber neu (gelb) – auch beim zweiten Öffnen.
    for _ in 0..2 {
        let opened = open_message(
            &fixture("pgp-signed-ed.eml"),
            &mut store,
            &ctx(&[], &anchors),
        )
        .unwrap();
        let sig = &opened.signatures[0];
        assert_eq!(sig.verdict, Verdict::ValidUnknown);
        assert!(sig.notes.first_seen);
        assert!(!sig.notes.key_changed);
    }
    // Nächste Mail desselben Absenders: bekannt (grün).
    let opened = open_message(
        &fixture("pgp-inline-signed.eml"),
        &mut store,
        &ctx(&[], &anchors),
    )
    .unwrap();
    assert_eq!(opened.verdict(), Some(Verdict::Valid));
    let record = store.tofu("ed@example.org").unwrap();
    assert_eq!(record.fingerprint, info.key.fingerprint);

    // Ein anderer Schlüssel für dieselbe Adresse: gelb mit „Schlüssel geändert“.
    let other_dir = TempDir::new("pgp-tofu-other");
    let mut other = common::store(&other_dir);
    let new_key = other
        .generate_openpgp("Ed Neu", "ed@example.org", &pw("geheim"))
        .unwrap();
    let unlocked = unlock(&other, &new_key);
    let raw = b"From: Ed <ed@example.org>\r\nTo: alice@example.org\r\nSubject: neu\r\nMessage-ID: <neu@example.org>\r\nContent-Type: text/plain\r\n\r\nNeuer Schluessel\r\n";
    let signed = franko_crypto::protect_message(
        raw,
        &other,
        &franko_crypto::Protection {
            method: Method::OpenPgp,
            sign: Some(&unlocked),
            encrypt_to: None,
            own: None,
            protect_headers: false,
            gossip: false,
        },
    )
    .unwrap();
    store
        .import_openpgp(
            other
                .export_openpgp_public(&new_key.key)
                .unwrap()
                .as_bytes(),
        )
        .unwrap();
    let opened = open_message(&signed, &mut store, &ctx(&[], &anchors)).unwrap();
    let sig = &opened.signatures[0];
    assert_eq!(sig.verdict, Verdict::ValidUnknown);
    assert!(sig.notes.key_changed);
    // Der Nutzer nimmt den neuen Schlüssel an: grün.
    store.accept_key("ed@example.org", &new_key.key).unwrap();
    let opened = open_message(&signed, &mut store, &ctx(&[], &anchors)).unwrap();
    assert_eq!(opened.verdict(), Some(Verdict::Valid));
}

#[test]
fn sender_mismatch_is_flagged() {
    let dir = TempDir::new("pgp-mismatch");
    let mut store = store(&dir);
    store.import_openpgp(&fixture("pgp-ed.pub.asc")).unwrap();
    let anchors = TrustAnchors::empty();
    let raw = String::from_utf8(fixture("pgp-signed-ed.eml"))
        .unwrap()
        .replace(
            "From: Franko Ed <ed@example.org>",
            "From: Mallory <mallory@example.org>",
        );
    let opened = open_message(raw.as_bytes(), &mut store, &ctx(&[], &anchors)).unwrap();
    let sig = &opened.signatures[0];
    assert_eq!(sig.verdict, Verdict::ValidUnknown);
    assert!(sig.notes.sender_mismatch);
}

#[test]
fn inline_pgp_is_read() {
    let dir = TempDir::new("pgp-inline");
    let mut store = store(&dir);
    store.import_openpgp(&fixture("pgp-ed.pub.asc")).unwrap();
    let ed = import_pgp_secret(&mut store, "pgp-ed.sec.asc");
    let anchors = TrustAnchors::empty();
    let opened = open_message(
        &fixture("pgp-inline-signed.eml"),
        &mut store,
        &ctx(&[], &anchors),
    )
    .unwrap();
    assert_eq!(opened.kind, CryptoKind::PgpInlineSigned);
    assert_eq!(opened.verdict(), Some(Verdict::Valid));
    assert!(!contains(&opened.message, "BEGIN PGP"));
    assert!(contains(&opened.message, "Hallo Franko,"));
    assert!(contains(&opened.message, "Grüße"));

    let unlocked = unlock(&store, &ed);
    let keys = [&unlocked];
    let opened = open_message(
        &fixture("pgp-inline-encrypted.eml"),
        &mut store,
        &ctx(&keys, &anchors),
    )
    .unwrap();
    assert_eq!(opened.kind, CryptoKind::PgpInlineEncrypted);
    assert_eq!(opened.encryption.as_ref().unwrap().key, ed.key);
    assert!(!contains(&opened.message, "BEGIN PGP"));
    assert!(contains(&opened.message, "Hallo Franko,"));
}

// ------------------------------------------------------------------------------------------------
// OpenPGP: Entschlüsseln

#[test]
fn gnupg_encrypted_mails_decrypt() {
    let dir = TempDir::new("pgp-decrypt");
    let mut store = store(&dir);
    let ed = import_pgp_secret(&mut store, "pgp-ed.sec.asc");
    let rsa = import_pgp_secret(&mut store, "pgp-rsa.sec.asc");
    let anchors = TrustAnchors::empty();

    // Gesperrt: die App muss nach der Passphrase fragen.
    let raw = fixture("pgp-encrypted-ed.eml");
    assert_eq!(decryption_keys(&raw, &store).unwrap(), vec![ed.key.clone()]);
    match open_message(&raw, &mut store, &ctx(&[], &anchors)) {
        Err(CryptoError::Locked(keys)) => assert_eq!(keys, vec![ed.key.clone()]),
        other => panic!("{other:?}"),
    }

    let ed_unlocked = unlock(&store, &ed);
    let rsa_unlocked = unlock(&store, &rsa);
    let keys = [&ed_unlocked, &rsa_unlocked];
    for (name, key) in [
        ("pgp-encrypted-ed.eml", &ed),
        ("pgp-encrypted-rsa.eml", &rsa),
    ] {
        let opened = open_message(&fixture(name), &mut store, &ctx(&keys, &anchors)).unwrap();
        assert_eq!(opened.kind, CryptoKind::PgpEncrypted);
        let enc = opened.encryption.as_ref().unwrap();
        assert_eq!(enc.method, Method::OpenPgp);
        assert_eq!(enc.key, key.key, "{name}");
        assert!(opened.signatures.is_empty());
        assert!(contains(&opened.message, "Subject: PGP/MIME verschl"));
        assert!(contains(&opened.message, "Hallo Franko,"));
        assert!(!contains(&opened.message, "multipart/encrypted"));
        assert!(!format!("{opened:?}").contains("Hallo"));
    }
}

#[test]
fn signed_and_encrypted_by_gnupg() {
    let dir = TempDir::new("pgp-sign-enc");
    let mut store = store(&dir);
    let ed = import_pgp_secret(&mut store, "pgp-ed.sec.asc");
    store.import_openpgp(&fixture("pgp-rsa.pub.asc")).unwrap();
    let unlocked = unlock(&store, &ed);
    let keys = [&unlocked];
    let anchors = TrustAnchors::empty();
    let opened = open_message(
        &fixture("pgp-signed-encrypted.eml"),
        &mut store,
        &ctx(&keys, &anchors),
    )
    .unwrap();
    assert!(opened.encryption.is_some());
    assert_eq!(opened.verdict(), Some(Verdict::Valid));
    assert!(
        opened.signatures[0]
            .signer
            .as_ref()
            .unwrap()
            .has_email("rsa@example.org")
    );
    assert!(contains(
        opened.signed_entity.as_ref().unwrap(),
        "Hallo Franko,"
    ));
}

#[test]
fn wrong_key_gives_a_clear_error_and_bzip2_opens() {
    let dir = TempDir::new("pgp-wrong");
    let mut store = store(&dir);
    let rsa = import_pgp_secret(&mut store, "pgp-rsa.sec.asc");
    let unlocked = unlock(&store, &rsa);
    let keys = [&unlocked];
    let anchors = TrustAnchors::empty();
    // An Ed verschlüsselt, nur RSA vorhanden.
    let raw = fixture("pgp-encrypted-ed.eml");
    assert!(decryption_keys(&raw, &store).unwrap().is_empty());
    assert_eq!(
        open_message(&raw, &mut store, &ctx(&keys, &anchors)).unwrap_err(),
        CryptoError::NoSecretKey
    );

    let ed = import_pgp_secret(&mut store, "pgp-ed.sec.asc");
    let ed_unlocked = unlock(&store, &ed);
    let keys = [&ed_unlocked];
    let opened =
        open_message(&fixture("pgp-bzip2.eml"), &mut store, &ctx(&keys, &anchors)).unwrap();
    assert_eq!(opened.kind, CryptoKind::PgpEncrypted);
    assert!(contains(&opened.message, "Hallo Franko,"));
}

#[test]
fn wrong_passphrases_are_rejected() {
    let dir = TempDir::new("pgp-pass");
    let mut store = store(&dir);
    assert_eq!(
        store
            .import_openpgp_secret(&fixture("pgp-ed.sec.asc"), &pw("falsch"), &pw("neu"))
            .unwrap_err(),
        CryptoError::WrongPassphrase
    );
    let ed = import_pgp_secret(&mut store, "pgp-ed.sec.asc");
    assert_eq!(
        store.unlock(&ed.key, &pw(PW)).unwrap_err(),
        CryptoError::WrongPassphrase
    );
    // Abgelegt ist der Schlüssel geschützt; Export bleibt geschützt und lässt sich mit der neuen
    // Passphrase wieder importieren.
    let exported = store.export_openpgp_secret(&ed.key).unwrap();
    let dir2 = TempDir::new("pgp-pass-2");
    let mut store2 = common::store(&dir2);
    let again = store2
        .import_openpgp_secret(exported.as_bytes(), &pw("geheim"), &pw("x"))
        .unwrap();
    assert_eq!(again.key, ed.key);
    assert!(
        store
            .export_openpgp_public(&ed.key)
            .unwrap()
            .contains("BEGIN PGP PUBLIC KEY BLOCK")
    );
}

// ------------------------------------------------------------------------------------------------
// S/MIME

#[test]
fn openssl_signatures_verify_against_test_ca() {
    let dir = TempDir::new("smime-verify");
    let mut store = store(&dir);
    let anchors = test_ca();
    for (name, kind) in [
        ("smime-signed.eml", CryptoKind::SmimeSigned),
        ("smime-signed-opaque.eml", CryptoKind::SmimeOpaqueSigned),
    ] {
        let opened = open_message(&fixture(name), &mut store, &ctx(&[], &anchors)).unwrap();
        assert_eq!(opened.kind, kind);
        assert_eq!(opened.verdict(), Some(Verdict::Valid), "{name}");
        let sig = &opened.signatures[0];
        assert_eq!(sig.method, Method::Smime);
        let signer = sig.signer.as_ref().unwrap();
        assert_eq!(signer.emails, vec!["alice@example.org"]);
        let cert = signer.cert.as_ref().unwrap();
        assert!(cert.subject.contains("CN=Franko alice"));
        assert!(cert.issuer.contains("Franko S-MIME Test CA"));
        assert!(!cert.serial.is_empty());
        assert!(cert.not_before < NOW && NOW < cert.not_after);
        assert_eq!(signer.algorithm, "RSA 2048");
        assert!(sig.signed_at.is_some());
        assert!(contains(
            opened.signed_entity.as_ref().unwrap(),
            "Hallo Franko,"
        ));
        assert!(contains(&opened.message, "Hallo Franko,"));
        assert!(contains(&opened.message, "Subject: S/MIME signiert"));
    }
    // Zertifikat aus der gültigen Signatur gemerkt (zum Verschlüsseln an Alice).
    assert!(store.find_for(Method::Smime, "alice@example.org").is_some());
}

#[test]
fn smime_untrusted_chain_and_explicit_trust() {
    let dir = TempDir::new("smime-trust");
    let mut store = store(&dir);
    let anchors = TrustAnchors::empty();
    let raw = fixture("smime-signed.eml");
    let opened = open_message(&raw, &mut store, &ctx(&[], &anchors)).unwrap();
    let sig = &opened.signatures[0];
    assert_eq!(sig.verdict, Verdict::ValidUnknown);
    assert!(sig.notes.untrusted_chain);
    // Der Nutzer vertraut Alice' Zertifikat ausdrücklich.
    let alice = KeyRef::smime(sig.signer_id.clone());
    store.set_trusted(&alice, true).unwrap();
    let opened = open_message(&raw, &mut store, &ctx(&[], &anchors)).unwrap();
    let sig = &opened.signatures[0];
    assert_eq!(sig.verdict, Verdict::Valid);
    assert!(sig.notes.verified);
    // … oder der CA (aus einer Datei importiert und vertraut).
    store.set_trusted(&alice, false).unwrap();
    let ca = store.import_certificates(&fixture("smime-ca.crt")).unwrap();
    assert!(ca[0].cert.as_ref().unwrap().ca);
    store.set_trusted(&ca[0].key, true).unwrap();
    let opened = open_message(&raw, &mut store, &ctx(&[], &anchors)).unwrap();
    assert_eq!(opened.verdict(), Some(Verdict::Valid));
}

#[test]
fn smime_tampered_expired_and_expiring() {
    let dir = TempDir::new("smime-neg");
    let mut store = store(&dir);
    let anchors = test_ca();
    let opened = open_message(
        &fixture("smime-signed-tampered.eml"),
        &mut store,
        &ctx(&[], &anchors),
    )
    .unwrap();
    assert_eq!(opened.verdict(), Some(Verdict::Invalid));
    assert!(opened.signed_entity.is_some());

    let opened = open_message(
        &fixture("smime-signed-expired.eml"),
        &mut store,
        &ctx(&[], &anchors),
    )
    .unwrap();
    let sig = &opened.signatures[0];
    assert_eq!(sig.verdict, Verdict::ValidUnknown);
    assert!(sig.notes.expired);
    assert!(!sig.notes.untrusted_chain);

    // Zehn Tage vor Ablauf von Alice' Zertifikat: gültig mit Warnung.
    let raw = fixture("smime-signed.eml");
    let opened = open_message(&raw, &mut store, &ctx(&[], &anchors)).unwrap();
    let not_after = opened.signatures[0]
        .signer
        .as_ref()
        .unwrap()
        .cert
        .as_ref()
        .unwrap()
        .not_after;
    let late = OpenContext {
        keys: &[],
        anchors: &anchors,
        now: not_after - 10 * 86_400,
        offers: franko_core::settings::KeyOffers::Ask,
    };
    let opened = open_message(&raw, &mut store, &late).unwrap();
    let sig = &opened.signatures[0];
    assert_eq!(sig.verdict, Verdict::Valid);
    assert!(sig.notes.expires_soon);
}

#[test]
fn pkcs12_modern_and_legacy_import() {
    for file in ["smime-alice.p12", "smime-alice-legacy.p12"] {
        let dir = TempDir::new("p12");
        let mut store = store(&dir);
        assert_eq!(
            store
                .import_pkcs12(&fixture(file), &pw("falsch"), &pw("geheim"))
                .unwrap_err(),
            CryptoError::WrongPassphrase,
            "{file}"
        );
        let info = store
            .import_pkcs12(&fixture(file), &pw(PW), &pw("geheim"))
            .unwrap();
        assert!(info.has_secret, "{file}");
        assert!(info.can_sign && info.can_encrypt);
        assert_eq!(info.emails, vec!["alice@example.org"]);
        // Die CA aus der Datei liegt mit in der Ablage.
        assert_eq!(store.list().len(), 2);
        // Privater Schlüssel nur verschlüsselt auf der Platte.
        let key_file = dir
            .path()
            .join("smime")
            .join(format!("{}.key", info.key.fingerprint));
        let pem = std::fs::read_to_string(key_file).unwrap();
        assert!(pem.starts_with("-----BEGIN ENCRYPTED PRIVATE KEY-----"));
        drop(store);
        let store = common::store(&dir);
        assert_eq!(
            store.unlock(&info.key, &pw("falsch")).unwrap_err(),
            CryptoError::WrongPassphrase
        );
        assert!(store.unlock(&info.key, &pw("geheim")).is_ok());
    }
}

#[test]
fn openssl_enveloped_mails_decrypt() {
    let dir = TempDir::new("smime-decrypt");
    let mut store = store(&dir);
    let alice = import_alice(&mut store);
    let anchors = test_ca();

    let raw = fixture("smime-enveloped.eml");
    assert_eq!(
        decryption_keys(&raw, &store).unwrap(),
        vec![alice.key.clone()]
    );
    match open_message(&raw, &mut store, &ctx(&[], &anchors)) {
        Err(CryptoError::Locked(keys)) => assert_eq!(keys, vec![alice.key.clone()]),
        other => panic!("{other:?}"),
    }
    let unlocked = unlock(&store, &alice);
    let keys = [&unlocked];
    for name in ["smime-enveloped.eml", "smime-enveloped-oaep.eml"] {
        let opened = open_message(&fixture(name), &mut store, &ctx(&keys, &anchors)).unwrap();
        assert_eq!(opened.kind, CryptoKind::SmimeEncrypted);
        let enc = opened.encryption.as_ref().unwrap();
        assert_eq!(enc.method, Method::Smime);
        assert_eq!(enc.key, alice.key);
        assert!(opened.signatures.is_empty());
        assert!(contains(&opened.message, "Hallo Franko,"), "{name}");
        assert!(!contains(&opened.message, "pkcs7-mime"));
    }
    // Signiert (Bob) und verschlüsselt (an Alice).
    let opened = open_message(
        &fixture("smime-signed-enveloped.eml"),
        &mut store,
        &ctx(&keys, &anchors),
    )
    .unwrap();
    assert!(opened.encryption.is_some());
    assert_eq!(opened.verdict(), Some(Verdict::Valid));
    assert!(
        opened.signatures[0]
            .signer
            .as_ref()
            .unwrap()
            .has_email("bob@example.org")
    );
    assert!(contains(&opened.message, "Hallo Franko,"));
}

#[test]
fn smime_wrong_key_is_a_clear_error() {
    let dir = TempDir::new("smime-wrong");
    let mut store = store(&dir);
    let bob = store
        .import_smime_key_pem(
            &fixture("smime-bob.crt"),
            &String::from_utf8(fixture("smime-bob.key")).unwrap(),
            &pw("geheim"),
        )
        .unwrap();
    let unlocked = unlock(&store, &bob);
    let keys = [&unlocked];
    let anchors = test_ca();
    assert_eq!(
        open_message(
            &fixture("smime-enveloped.eml"),
            &mut store,
            &ctx(&keys, &anchors)
        )
        .unwrap_err(),
        CryptoError::NoSecretKey
    );
}

#[test]
fn system_trust_anchors_load() {
    // Je nach System unterschiedlich viele; wichtig ist nur, dass das Laden nicht scheitert.
    let anchors = TrustAnchors::system();
    eprintln!("{} Vertrauensanker des Systems", anchors.len());
    let mut own = TrustAnchors::empty();
    assert_eq!(own.add(&fixture("smime-ca.crt")).unwrap(), 1);
    assert_eq!(own.add(&fixture("smime-ca.crt")).unwrap(), 1);
    assert_eq!(own.len(), 1);
}
