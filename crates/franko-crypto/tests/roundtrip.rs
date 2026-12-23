//! Von Franko geschützte Mails: zurücklesen (auch die Kopie in „Gesendet“ mit dem eigenen
//! Schlüssel) und mit GnuPG bzw. OpenSSL prüfen. Fehlen `gpg` oder `openssl`, wird nur dieser
//! Teil übersprungen.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::*;
use franko_crypto::{
    CryptoError, CryptoKind, KeyInfo, KeyStore, Method, OpenContext, Protection, TrustAnchors,
    UnlockedKey, Verdict, mime, open_message, protect_message,
};
use franko_mime::Mailbox;
use franko_mime::compose::{BodyKind, OutAttachment, Outgoing, Purpose, build};

/// Eine Mail, wie das Verfassen-Fenster sie baut: Markdown (Text + HTML), langer Absatz
/// (format=flowed mit Leerzeichen am Zeilenende), eine Zeile mit „From “ am Anfang, Umlaute,
/// ein Anhang und eine Blindkopie.
fn outgoing(from: (&str, &str), to: &str, bcc: Option<&str>) -> Outgoing {
    Outgoing {
        from: Mailbox::new(Some(from.0), Some(from.1)),
        to: vec![Mailbox::new(None, Some(to))],
        bcc: bcc
            .map(|b| vec![Mailbox::new(None, Some(b))])
            .unwrap_or_default(),
        subject: "Geheimer Plan für Freitag".into(),
        text: "Hallo,\n\nein ziemlich langer Absatz, der umgebrochen werden muss, damit format=flowed \
Leerzeichen am Zeilenende erzeugt – die Signatur muss das überstehen.\n\nFrom here on: \
eine Zeile, die mit From beginnt.\n\n**Grüße**\nAnna"
            .into(),
        kind: BodyKind::Markdown,
        html: String::new(),
        related: Vec::new(),
        attachments: vec![OutAttachment {
            name: "notiz.txt".into(),
            mime: "text/plain".into(),
            data: b"Anhang mit Leerzeichen am Ende   \nund \xc3\xbc\n".to_vec(),
        }],
        message_id: "<roundtrip@example.org>".into(),
        date: NOW,
        ..Default::default()
    }
}

fn ctx<'a>(keys: &'a [&'a UnlockedKey], anchors: &'a TrustAnchors) -> OpenContext<'a> {
    OpenContext {
        keys,
        anchors,
        now: NOW,
        offers: franko_core::settings::KeyOffers::Ask,
    }
}

fn sign_only<'a>(method: Method, key: &'a UnlockedKey) -> Protection<'a> {
    Protection {
        method,
        sign: Some(key),
        encrypt_to: None,
        own: None,
        protect_headers: false,
        gossip: false,
    }
}

/// Anna mit eigenem OpenPGP-Schlüssel (Ed25519/Cv25519, von Franko erzeugt).
fn anna(dir: &TempDir) -> (KeyStore, KeyInfo) {
    let mut store = store(dir);
    let info = store
        .generate_openpgp("Anna", "anna@example.org", &pw("geheim"))
        .unwrap();
    (store, info)
}

// ------------------------------------------------------------------------------------------------
// OpenPGP

#[test]
fn pgp_signed_roundtrip() {
    let dir = TempDir::new("rt-pgp-sign");
    let (mut store, info) = anna(&dir);
    let key = unlock(&store, &info);
    let raw = build(
        &outgoing(("Anna", "anna@example.org"), "ed@example.org", None),
        Purpose::Send,
    )
    .unwrap();
    let signed = protect_message(&raw, &store, &sign_only(Method::OpenPgp, &key)).unwrap();
    assert_eq!(franko_crypto::detect(&signed), CryptoKind::PgpSigned);
    assert!(contains(&signed, "micalg=pgp-sha256"));
    assert!(contains(&signed, "Subject: "));

    // Eigene Mail: eigener Schlüssel, grün.
    let anchors = TrustAnchors::empty();
    let opened = open_message(&signed, &mut store, &ctx(&[], &anchors)).unwrap();
    assert_eq!(opened.verdict(), Some(Verdict::Valid));
    assert!(opened.signatures[0].notes.verified);

    // Empfänger mit importiertem öffentlichem Schlüssel.
    let other_dir = TempDir::new("rt-pgp-sign-b");
    let mut other = common::store(&other_dir);
    other
        .import_openpgp(store.export_openpgp_public(&info.key).unwrap().as_bytes())
        .unwrap();
    let opened = open_message(&signed, &mut other, &ctx(&[], &anchors)).unwrap();
    assert_eq!(opened.verdict(), Some(Verdict::Valid));
    assert!(contains(&opened.message, "multipart/alternative"));
    assert!(contains(&opened.message, "notiz.txt"));

    // Text im signierten Teil unterwegs verändert: rot.
    let body_tampered = String::from_utf8(signed.clone())
        .unwrap()
        .replacen("Hallo,", "Hallo!", 1);
    assert_ne!(body_tampered.as_bytes(), signed.as_slice());
    let opened = open_message(body_tampered.as_bytes(), &mut other, &ctx(&[], &anchors)).unwrap();
    assert_eq!(opened.verdict(), Some(Verdict::Invalid));

    // GnuPG prüft die abgetrennte Signatur über die signierte Entität.
    if let Some(gpg) = Gpg::new() {
        gpg.import(store.export_openpgp_public(&info.key).unwrap().as_bytes());
        let opened = open_message(&signed, &mut other, &ctx(&[], &anchors)).unwrap();
        let data = gpg.write("data", opened.signed_entity.as_ref().unwrap());
        let sig = gpg.write("sig.asc", armor(&signed, "PGP SIGNATURE").as_bytes());
        let out = gpg.run(&["--verify", path(&sig), path(&data)]);
        assert!(out.contains("[GNUPG:] GOODSIG"), "{out}");
    }
}

#[test]
fn pgp_encrypted_roundtrip_with_sent_copy() {
    let dir = TempDir::new("rt-pgp-enc");
    let (mut store, info) = anna(&dir);
    store.import_openpgp(&fixture("pgp-ed.pub.asc")).unwrap();
    store.import_openpgp(&fixture("pgp-rsa.pub.asc")).unwrap();
    let key = unlock(&store, &info);
    let mail = outgoing(
        ("Anna", "anna@example.org"),
        "ed@example.org",
        Some("rsa@example.org"),
    );
    let rcpts = vec!["ed@example.org".to_owned(), "rsa@example.org".to_owned()];
    let protection = Protection {
        method: Method::OpenPgp,
        sign: Some(&key),
        encrypt_to: Some(&rcpts),
        own: None,
        protect_headers: false,
        gossip: false,
    };
    let sent = protect_message(&build(&mail, Purpose::Send).unwrap(), &store, &protection).unwrap();
    assert_eq!(franko_crypto::detect(&sent), CryptoKind::PgpEncrypted);
    assert!(!contains(&sent, "Hallo"));
    assert!(!contains(&sent, "Bcc:"));
    // Kopie für „Gesendet“: äußere Kopfzeilen der Kopie (mit Bcc), dieselbe geschützte Entität.
    let copy = mime::with_entity_of(&build(&mail, Purpose::Copy).unwrap(), &sent);
    assert!(contains(&copy, "Bcc: rsa@example.org"));
    assert!(!contains(&copy, "Hallo"));

    // Die Kopie ist mit dem eigenen Schlüssel lesbar.
    let anchors = TrustAnchors::empty();
    let keys = [&key];
    let opened = open_message(&copy, &mut store, &ctx(&keys, &anchors)).unwrap();
    assert_eq!(opened.encryption.as_ref().unwrap().key, info.key);
    assert_eq!(opened.verdict(), Some(Verdict::Valid));
    assert!(contains(&opened.message, "Bcc: rsa@example.org"));
    assert!(contains(&opened.message, "Hallo,"));
    assert!(contains(&opened.message, "notiz.txt"));

    // Der Empfänger (GnuPG-Schlüssel aus den Fixtures) liest sie auch.
    let ed_dir = TempDir::new("rt-pgp-enc-ed");
    let mut ed_store = common::store(&ed_dir);
    let ed = import_pgp_secret(&mut ed_store, "pgp-ed.sec.asc");
    let ed_key = unlock(&ed_store, &ed);
    let keys = [&ed_key];
    let opened = open_message(&sent, &mut ed_store, &ctx(&keys, &anchors)).unwrap();
    assert_eq!(opened.verdict(), Some(Verdict::NoPublicKey));
    assert!(contains(&opened.message, "Hallo,"));

    // GnuPG entschlüsselt und prüft die Signatur – mit einem Schlüssel, den gpg selbst erzeugt:
    // Geheime Schlüssel aus einer neueren GnuPG-Version nimmt gpg 2.4.4 (Ubuntu 24.04) mit
    // „Bad passphrase“ nicht an.
    if let Some(gpg) = Gpg::new() {
        let out = gpg.run(&[
            "--quick-generate-key",
            "GnuPG <gpg@example.org>",
            "future-default",
            "default",
            "never",
        ]);
        assert!(out.contains("KEY_CREATED"), "{out}");
        let public = gpg.dir.path().join("gpg.pub.asc");
        gpg.run(&[
            "--armor",
            "--output",
            path(&public),
            "--export",
            "gpg@example.org",
        ]);
        store
            .import_openpgp(&std::fs::read(&public).unwrap())
            .unwrap();
        let mail = outgoing(("Anna", "anna@example.org"), "gpg@example.org", None);
        let rcpts = vec!["gpg@example.org".to_owned()];
        // Mit geschütztem Betreff (RFC 9788, ADR 0023): außen „[...]“, innen der echte.
        let protection = Protection {
            method: Method::OpenPgp,
            sign: Some(&key),
            encrypt_to: Some(&rcpts),
            own: None,
            protect_headers: true,
            gossip: false,
        };
        let sent =
            protect_message(&build(&mail, Purpose::Send).unwrap(), &store, &protection).unwrap();
        assert_eq!(subject(&sent).as_deref(), Some(mime::OBSCURED_SUBJECT));
        gpg.import(store.export_openpgp_public(&info.key).unwrap().as_bytes());
        let enc = gpg.write("enc.asc", armor(&sent, "PGP MESSAGE").as_bytes());
        let plain = gpg.dir.path().join("plain");
        let out = gpg.run(&["--output", path(&plain), "--decrypt", path(&enc)]);
        assert!(out.contains("[GNUPG:] DECRYPTION_OKAY"), "{out}");
        assert!(out.contains("[GNUPG:] GOODSIG"), "{out}");
        let plain = std::fs::read(plain).unwrap();
        assert!(contains(&plain, "multipart/mixed"));
        assert!(contains(&plain, "Hallo,"));
        assert!(contains(&plain, "hp=\"cipher\""));
        assert!(contains(&plain, "protected-headers=\"v1\""));
        assert_eq!(
            subject(&plain).as_deref(),
            Some("Geheimer Plan für Freitag")
        );
    }
}

/// Autocrypt-`keydata` (verkleinert, ADR 0023) liest GnuPG ein: eine User-ID, ein
/// Unterschlüssel zum Verschlüsseln.
#[test]
fn autocrypt_keydata_imports_into_gnupg() {
    let dir = TempDir::new("rt-autocrypt");
    let (store, info) = anna(&dir);
    let header = store
        .autocrypt_for(&info.key, "anna@example.org", true)
        .unwrap();
    let parsed = franko_crypto::Autocrypt::parse(&header.to_value()).unwrap();
    assert_eq!(parsed.keydata, header.keydata);
    if let Some(gpg) = Gpg::new() {
        gpg.import(&header.keydata);
        let listed = gpg.stdout(&["--with-colons", "--list-keys", "anna@example.org"]);
        let count = |kind: &str| listed.lines().filter(|l| l.starts_with(kind)).count();
        assert_eq!(count("pub:"), 1, "{listed}");
        assert_eq!(count("uid:"), 1, "{listed}");
        assert_eq!(count("sub:"), 1, "{listed}");
        assert!(listed.contains(&info.key.fingerprint), "{listed}");
    }
}

#[test]
fn pgp_encryption_needs_all_keys_and_an_own_key() {
    let dir = TempDir::new("rt-pgp-missing");
    let (store, info) = anna(&dir);
    let key = unlock(&store, &info);
    let raw = build(
        &outgoing(("Anna", "anna@example.org"), "ed@example.org", None),
        Purpose::Send,
    )
    .unwrap();
    let rcpts = vec!["ed@example.org".to_owned(), "anna@example.org".to_owned()];
    let missing = protect_message(
        &raw,
        &store,
        &Protection {
            method: Method::OpenPgp,
            sign: Some(&key),
            encrypt_to: Some(&rcpts),
            own: None,
            protect_headers: false,
            gossip: false,
        },
    )
    .unwrap_err();
    assert_eq!(
        missing,
        CryptoError::MissingKeys(vec!["ed@example.org".into()])
    );
    assert_eq!(
        store.missing_for(Method::OpenPgp, &["ed@example.org", "anna@example.org"]),
        vec!["ed@example.org"]
    );
    let own_only = vec!["anna@example.org".to_owned()];
    let empty_dir = TempDir::new("rt-pgp-noown");
    let empty = common::store(&empty_dir);
    assert_eq!(
        protect_message(
            &raw,
            &empty,
            &Protection {
                method: Method::OpenPgp,
                sign: None,
                encrypt_to: Some(&own_only),
                own: None,
                protect_headers: false,
                gossip: false,
            },
        )
        .unwrap_err(),
        CryptoError::NoOwnKey
    );
    // Mit eigenem Schlüssel ohne Signatur: unsigniert verschlüsselt.
    let enc = protect_message(
        &raw,
        &store,
        &Protection {
            method: Method::OpenPgp,
            sign: None,
            encrypt_to: Some(&own_only),
            own: Some(&info.key),
            protect_headers: false,
            gossip: false,
        },
    )
    .unwrap();
    assert_eq!(franko_crypto::detect(&enc), CryptoKind::PgpEncrypted);
}

// ------------------------------------------------------------------------------------------------
// S/MIME

#[test]
fn smime_signed_roundtrip() {
    let dir = TempDir::new("rt-smime-sign");
    let mut store = store(&dir);
    let alice = import_alice(&mut store);
    let key = unlock(&store, &alice);
    let raw = build(
        &outgoing(("Alice", "alice@example.org"), "bob@example.org", None),
        Purpose::Send,
    )
    .unwrap();
    let signed = protect_message(&raw, &store, &sign_only(Method::Smime, &key)).unwrap();
    assert_eq!(franko_crypto::detect(&signed), CryptoKind::SmimeSigned);
    assert!(contains(&signed, "micalg=sha-256"));

    let other_dir = TempDir::new("rt-smime-sign-b");
    let mut other = common::store(&other_dir);
    let anchors = test_ca();
    let opened = open_message(&signed, &mut other, &ctx(&[], &anchors)).unwrap();
    assert_eq!(opened.verdict(), Some(Verdict::Valid));
    assert!(contains(&opened.message, "notiz.txt"));
    // Die Kette (Test-CA) ging mit: ohne Anker nur gelb, aber prüfbar.
    let none = TrustAnchors::empty();
    let opened = open_message(&signed, &mut other, &ctx(&[], &none)).unwrap();
    assert_eq!(opened.verdict(), Some(Verdict::ValidUnknown));

    if openssl() {
        let tmp = TempDir::new("rt-smime-sign-openssl");
        let mail = write(&tmp, "signed.eml", &signed);
        let out = tmp.path().join("content");
        openssl_ok(&[
            "cms",
            "-verify",
            "-in",
            path(&mail),
            "-CAfile",
            path(&fixtures().join("smime-ca.crt")),
            "-out",
            path(&out),
        ]);
        let content = std::fs::read(out).unwrap();
        assert!(contains(&content, "multipart/mixed"));
    }
}

#[test]
fn smime_encrypted_roundtrip_with_sent_copy() {
    let dir = TempDir::new("rt-smime-enc");
    let mut store = store(&dir);
    let alice = import_alice(&mut store);
    store
        .import_certificates(&fixture("smime-bob.crt"))
        .unwrap();
    let key = unlock(&store, &alice);
    let mail = outgoing(("Alice", "alice@example.org"), "bob@example.org", None);
    let rcpts = vec!["bob@example.org".to_owned()];
    // Mit geschütztem Betreff (RFC 9788, ADR 0023).
    let protection = Protection {
        method: Method::Smime,
        sign: Some(&key),
        encrypt_to: Some(&rcpts),
        own: None,
        protect_headers: true,
        gossip: false,
    };
    let sent = protect_message(&build(&mail, Purpose::Send).unwrap(), &store, &protection).unwrap();
    assert_eq!(franko_crypto::detect(&sent), CryptoKind::SmimeEncrypted);
    assert_eq!(subject(&sent).as_deref(), Some(mime::OBSCURED_SUBJECT));
    assert!(contains(&sent, "smime-type=enveloped-data"));
    assert!(!contains(&sent, "Hallo"));
    let copy = mime::with_entity_of(&build(&mail, Purpose::Copy).unwrap(), &sent);

    let anchors = test_ca();
    let keys = [&key];
    let opened = open_message(&copy, &mut store, &ctx(&keys, &anchors)).unwrap();
    assert_eq!(opened.encryption.as_ref().unwrap().key, alice.key);
    assert_eq!(opened.verdict(), Some(Verdict::Valid));
    assert!(contains(&opened.message, "Hallo,"));

    // Bob liest sie mit seinem Schlüssel.
    let bob_dir = TempDir::new("rt-smime-enc-bob");
    let mut bob_store = common::store(&bob_dir);
    let bob = bob_store
        .import_smime_key_pem(
            &fixture("smime-bob.crt"),
            &String::from_utf8(fixture("smime-bob.key")).unwrap(),
            &pw("geheim"),
        )
        .unwrap();
    let bob_key = unlock(&bob_store, &bob);
    let keys = [&bob_key];
    let opened = open_message(&sent, &mut bob_store, &ctx(&keys, &anchors)).unwrap();
    assert_eq!(opened.verdict(), Some(Verdict::Valid));
    assert!(contains(&opened.message, "Hallo,"));
    assert_eq!(
        subject(&opened.message).as_deref(),
        Some("Geheimer Plan für Freitag")
    );

    // Ohne Bobs Zertifikat in der Ablage: klarer Fehler.
    let unknown = vec!["carol@example.org".to_owned()];
    assert_eq!(
        protect_message(
            &build(&mail, Purpose::Send).unwrap(),
            &store,
            &Protection {
                encrypt_to: Some(&unknown),
                ..protection
            }
        )
        .unwrap_err(),
        CryptoError::MissingKeys(vec!["carol@example.org".into()])
    );

    if openssl() {
        let tmp = TempDir::new("rt-smime-enc-openssl");
        let mail = write(&tmp, "enc.eml", &sent);
        let dec = tmp.path().join("dec.eml");
        let f = fixtures();
        openssl_ok(&[
            "cms",
            "-decrypt",
            "-in",
            path(&mail),
            "-recip",
            path(&f.join("smime-bob.crt")),
            "-inkey",
            path(&f.join("smime-bob.key")),
            "-out",
            path(&dec),
        ]);
        let content = tmp.path().join("content");
        openssl_ok(&[
            "cms",
            "-verify",
            "-in",
            path(&dec),
            "-CAfile",
            path(&f.join("smime-ca.crt")),
            "-out",
            path(&content),
        ]);
        let content = std::fs::read(content).unwrap();
        assert!(contains(&content, "Hallo,"));
        assert!(contains(&content, "hp=\"cipher\""));
        assert_eq!(
            subject(&content).as_deref(),
            Some("Geheimer Plan für Freitag")
        );
    }
}

#[test]
fn smime_store_persists_and_exports() {
    let dir = TempDir::new("rt-smime-store");
    let alice = {
        let mut store = store(&dir);
        import_alice(&mut store)
    };
    let mut store = common::store(&dir);
    assert_eq!(store.own_keys().len(), 1);
    let pem = store.export_certificate(&alice.key).unwrap();
    assert!(pem.starts_with("-----BEGIN CERTIFICATE-----"));
    assert_eq!(
        store
            .own_key_for(Method::Smime, "Alice@Example.org")
            .map(|k| k.key),
        Some(alice.key.clone())
    );
    store
        .change_passphrase(&alice.key, &pw("geheim"), &pw("neu"))
        .unwrap();
    assert!(store.unlock(&alice.key, &pw("neu")).is_ok());
    store.delete(&alice.key).unwrap();
    assert!(store.own_keys().is_empty());
    assert_eq!(
        store.delete(&alice.key).unwrap_err(),
        CryptoError::KeyNotFound
    );
}

// ------------------------------------------------------------------------------------------------
// Werkzeuge

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn write(dir: &TempDir, name: &str, data: &[u8]) -> PathBuf {
    let p = dir.path().join(name);
    std::fs::write(&p, data).unwrap();
    p
}

/// Der erste ASCII-Armor-Block mit diesem Namen.
fn armor(data: &[u8], label: &str) -> String {
    let text = String::from_utf8_lossy(data);
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let start = text.find(&begin).unwrap();
    let stop = text[start..].find(&end).unwrap() + start + end.len();
    format!("{}\n", &text[start..stop])
}

/// GnuPG mit eigenem, temporärem Schlüsselbund.
struct Gpg {
    dir: TempDir,
}

impl Gpg {
    fn new() -> Option<Self> {
        // Das gpg von Git for Windows ist ein MSYS-Programm und versteht `GNUPGHOME=C:\…` nicht;
        // die Gegenprobe mit GnuPG läuft unter Linux (in der CI Pflicht) und macOS.
        if cfg!(windows) || !tool("gpg", "--version") {
            return None;
        }
        let dir = TempDir::short("gpg");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700));
        }
        Some(Self { dir })
    }

    fn write(&self, name: &str, data: &[u8]) -> PathBuf {
        write(&self.dir, name, data)
    }

    /// Führt gpg aus; liefert die Statuszeilen (`[GNUPG:] …`) und Meldungen.
    fn run(&self, args: &[&str]) -> String {
        let out = Command::new("gpg")
            .env("GNUPGHOME", self.dir.path())
            .env("LC_ALL", "C")
            .args([
                "--batch",
                "--yes",
                "--no-tty",
                "--trust-model",
                "always",
                "--pinentry-mode",
                "loopback",
                "--passphrase",
                PW,
                "--status-fd",
                "2",
            ])
            .args(args)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stderr).into_owned()
    }

    /// Führt gpg aus und liefert die Ausgabe (etwa von `--list-keys`).
    fn stdout(&self, args: &[&str]) -> String {
        let out = Command::new("gpg")
            .env("GNUPGHOME", self.dir.path())
            .env("LC_ALL", "C")
            .args(["--batch", "--no-tty"])
            .args(args)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn import(&self, data: &[u8]) {
        let p = self.write("import.asc", data);
        let out = self.run(&["--import", path(&p)]);
        assert!(out.contains("IMPORT_OK"), "{out}");
    }
}

impl Drop for Gpg {
    fn drop(&mut self) {
        let _ = Command::new("gpgconf")
            .env("GNUPGHOME", self.dir.path())
            .args(["--kill", "all"])
            .output();
    }
}

/// Betreff einer Mail bzw. Entität (dekodiert).
fn subject(raw: &[u8]) -> Option<String> {
    franko_mime::parse(raw).subject
}

fn openssl() -> bool {
    tool("openssl", "version")
}

fn openssl_ok(args: &[&str]) {
    let out = Command::new("openssl").args(args).output().unwrap();
    assert!(
        out.status.success(),
        "openssl {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
