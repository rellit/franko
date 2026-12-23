//! Eigene Schlüssel pflegen (M17 Teil C, ADR 0023 §5, §6): Ablauf nach drei Jahren,
//! **Gültigkeit verlängern …**, **Adresse hinzufügen**, **Widerrufen …**, WKD-Dateien, Web Key
//! Service und Autocrypt Setup Message – jeweils mit Gegenprobe in GnuPG (`gpg`,
//! `gpg-wks-server`, `gpg-wks-client`). Fehlen die Werkzeuge, wird nur die Gegenprobe
//! übersprungen.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::process::Command;

use common::*;
use franko_crypto::{
    CryptoError, KeyInfo, KeyStore, Method, OpenContext, PublishState, PublishTarget,
    RevocationReason, TrustAnchors, open_message, wks,
};

const YEAR: i64 = 365 * 86_400;

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn generated(store: &mut KeyStore, email: &str) -> KeyInfo {
    store
        .generate_openpgp("Anna Beispiel", email, &pw("geheim"))
        .unwrap()
}

/// Felder der ersten Zeile `kind` aus `gpg --with-colons`.
fn colons(listing: &str, kind: &str) -> Vec<String> {
    listing
        .lines()
        .find(|l| l.starts_with(&format!("{kind}:")))
        .unwrap_or_else(|| panic!("keine {kind}-Zeile in {listing}"))
        .split(':')
        .map(str::to_owned)
        .collect()
}

fn gpg_list(gpg: &Gpg, fpr: &str) -> String {
    gpg.stdout(&["--with-colons", "--fixed-list-mode", "--list-keys", fpr])
}

#[test]
fn new_keys_expire_after_three_years_and_get_a_revocation_certificate() {
    let dir = TempDir::new("expiry");
    let mut store = store(&dir);
    let before = now();
    let info = generated(&mut store, "anna@example.org");
    let expires = info.expires.expect("läuft ab");
    assert!((expires - info.created - 3 * YEAR).abs() <= 1, "{expires}");
    assert!(info.created >= before - 1);
    let rev = store.revocation_certificate(&info.key).unwrap();
    assert!(rev.contains("-----BEGIN PGP PUBLIC KEY BLOCK-----"));
    assert!(
        dir.path()
            .join(format!("openpgp/{}.rev.asc", info.key.fingerprint))
            .exists()
    );
    // Die Ablage lädt die Datei nicht als Schlüssel.
    let again = KeyStore::open_with(dir.path(), franko_crypto::KdfStrength::Weak).unwrap();
    assert_eq!(again.list().len(), 1);

    if let Some(gpg) = Gpg::new() {
        gpg.import(store.export_openpgp_public(&info.key).unwrap().as_bytes());
        let list = gpg_list(&gpg, &info.key.fingerprint);
        assert_eq!(colons(&list, "pub")[6], expires.to_string(), "{list}");
        assert_eq!(colons(&list, "sub")[6], expires.to_string(), "{list}");
    }
}

#[test]
fn keys_close_to_expiry_are_flagged_thirty_days_ahead() {
    let dir = TempDir::new("expiry-soon");
    let mut store = store(&dir);
    // Vor fast drei Jahren erzeugt: läuft in zehn Tagen ab.
    let info = store
        .generate_openpgp_at(
            "Anna",
            "anna@example.org",
            &pw("geheim"),
            Some(now() - 3 * YEAR + 10 * 86_400),
        )
        .unwrap();
    let t = now();
    assert!(info.expires_soon_at(t) && !info.expired_at(t));
    assert!(
        !info.expires_soon_at(t - 30 * 86_400),
        "40 Tage vorher noch nicht"
    );
    assert!(info.expired_at(t + 11 * 86_400));
    // Verlängern zählt ab heute.
    let renewed = store.extend_openpgp(&info.key, &pw("geheim"), 1).unwrap();
    assert!(!renewed.expires_soon_at(now()));
    assert!((renewed.expires.unwrap() - now() - YEAR).abs() <= 2);
    if let Some(gpg) = Gpg::new() {
        gpg.import(store.export_openpgp_public(&info.key).unwrap().as_bytes());
        let list = gpg_list(&gpg, &info.key.fingerprint);
        assert_eq!(colons(&list, "pub")[5], info.created.to_string(), "{list}");
        assert_eq!(
            colons(&list, "pub")[6],
            renewed.expires.unwrap().to_string(),
            "{list}"
        );
    }
}

#[test]
fn extending_moves_the_expiry_of_key_and_subkeys() {
    let dir = TempDir::new("extend");
    let mut store = store(&dir);
    let info = generated(&mut store, "anna@example.org");
    let old = store.export_openpgp_public(&info.key).unwrap();
    assert_eq!(
        store
            .extend_openpgp(&info.key, &pw("falsch"), 2)
            .unwrap_err(),
        CryptoError::WrongPassphrase
    );
    let start = now();
    let extended = store.extend_openpgp(&info.key, &pw("geheim"), 2).unwrap();
    let expires = extended.expires.unwrap();
    assert!((expires - (start + 2 * YEAR)).abs() <= 2, "{expires}");
    // Weiter geschützt, weiter nutzbar.
    assert!(store.unlock(&info.key, &pw("geheim")).is_ok());
    assert!(
        store
            .own_key_for(Method::OpenPgp, "anna@example.org")
            .is_some()
    );
    // Neu geladen: derselbe Stand.
    let again = KeyStore::open_with(dir.path(), franko_crypto::KdfStrength::Weak).unwrap();
    assert_eq!(again.own_keys()[0].expires, Some(expires));

    if let Some(gpg) = Gpg::new() {
        // Der neue Stand allein (Erzeugen und Verlängern fielen hier in dieselbe Sekunde; bei
        // gleich alten Signaturen nimmt GnuPG für Unterschlüssel die erste).
        let _ = old;
        gpg.import(store.export_openpgp_public(&info.key).unwrap().as_bytes());
        let list = gpg_list(&gpg, &info.key.fingerprint);
        assert_eq!(colons(&list, "pub")[6], expires.to_string(), "{list}");
        assert_eq!(colons(&list, "sub")[6], expires.to_string(), "{list}");
        assert_eq!(colons(&list, "pub")[1], "-", "{list}");
    }
}

#[test]
fn adding_an_address_adds_a_user_id() {
    let dir = TempDir::new("uid");
    let mut store = store(&dir);
    let info = generated(&mut store, "anna@example.org");
    let added = store
        .add_openpgp_user_id(
            &info.key,
            &pw("geheim"),
            "Anna Beispiel",
            "Anna@Work.Example",
        )
        .unwrap();
    assert_eq!(added.emails, ["anna@example.org", "anna@work.example"]);
    assert_eq!(added.expires, info.expires);
    assert!(
        store
            .own_key_for(Method::OpenPgp, "anna@work.example")
            .is_some()
    );
    // Schon vorhanden oder ungültig: abgelehnt.
    assert!(
        store
            .add_openpgp_user_id(&info.key, &pw("geheim"), "", "anna@work.example")
            .is_err()
    );
    assert!(
        store
            .add_openpgp_user_id(&info.key, &pw("geheim"), "", "x <y@z>")
            .is_err()
    );

    if let Some(gpg) = Gpg::new() {
        gpg.import(store.export_openpgp_public(&info.key).unwrap().as_bytes());
        let list = gpg_list(&gpg, &info.key.fingerprint);
        let uids: Vec<&str> = list.lines().filter(|l| l.starts_with("uid:")).collect();
        assert_eq!(uids.len(), 2, "{list}");
        assert!(
            uids.iter().any(|l| l.contains("Anna Beispiel <Anna@Work.Example>")
                && l.starts_with("uid:-:")),
            "{list}"
        );
    }
}

#[test]
fn revoking_with_a_reason_or_the_stored_certificate() {
    let dir = TempDir::new("revoke");
    let mut store = store(&dir);
    let info = generated(&mut store, "anna@example.org");
    let public_before = store.export_openpgp_public(&info.key).unwrap();
    let rev = store.revocation_certificate(&info.key).unwrap();
    let revoked = store
        .revoke_openpgp(&info.key, Some(&pw("geheim")), RevocationReason::Superseded)
        .unwrap();
    assert!(revoked.revoked);
    // Signiert nicht mehr, geht nicht mehr per Autocrypt hinaus, lässt sich nicht verlängern.
    assert!(
        store
            .own_key_for(Method::OpenPgp, "anna@example.org")
            .is_none()
    );
    assert_eq!(
        store
            .autocrypt_for(&info.key, "anna@example.org", false)
            .unwrap_err(),
        CryptoError::NoOwnKey
    );
    assert!(store.extend_openpgp(&info.key, &pw("geheim"), 1).is_err());

    // Ohne Passphrase: das abgelegte Widerrufszertifikat.
    let dir2 = TempDir::new("revoke-cert");
    let mut other = common::store(&dir2);
    let info2 = generated(&mut other, "bernd@example.org");
    let revoked2 = other
        .revoke_openpgp(&info2.key, None, RevocationReason::Unspecified)
        .unwrap();
    assert!(revoked2.revoked);

    if let Some(gpg) = Gpg::new() {
        gpg.import(store.export_openpgp_public(&info.key).unwrap().as_bytes());
        let list = gpg_list(&gpg, &info.key.fingerprint);
        assert_eq!(colons(&list, "pub")[1], "r", "{list}");
        // Das Widerrufszertifikat allein, wie GnuPG es einliest.
        gpg.import(public_before.as_bytes());
        let other_gpg = Gpg::new().unwrap();
        other_gpg.import(public_before.as_bytes());
        let p = other_gpg.write("rev.asc", rev.as_bytes());
        let out = other_gpg.run(&["--import", path(&p)]);
        assert!(out.contains("revocation certificate imported"), "{out}");
        let list = gpg_list(&other_gpg, &info.key.fingerprint);
        assert_eq!(colons(&list, "pub")[1], "r", "{list}");
        let gpg2 = Gpg::new().unwrap();
        gpg2.import(other.export_openpgp_public(&info2.key).unwrap().as_bytes());
        let list = gpg_list(&gpg2, &info2.key.fingerprint);
        assert_eq!(colons(&list, "pub")[1], "r", "{list}");
    }
}

#[test]
fn publication_state_is_kept_per_target_and_address() {
    let dir = TempDir::new("publish");
    let mut store = store(&dir);
    let info = generated(&mut store, "anna@example.org");
    assert!(store.publications(&info.key).is_empty());
    store
        .set_publication(
            &info.key,
            PublishTarget::KeysOpenpgpOrg,
            "Anna@example.org",
            PublishState::Pending,
        )
        .unwrap();
    store
        .set_publication(&info.key, PublishTarget::Hkp, "", PublishState::Published)
        .unwrap();
    assert_eq!(
        store.pending_publication(PublishTarget::KeysOpenpgpOrg, "anna@example.org"),
        Some(info.key.clone())
    );
    assert_eq!(
        store.pending_publication(PublishTarget::Mailvelope, "anna@example.org"),
        None
    );
    store
        .set_publication(
            &info.key,
            PublishTarget::KeysOpenpgpOrg,
            "anna@example.org",
            PublishState::Published,
        )
        .unwrap();
    let again = KeyStore::open_with(dir.path(), franko_crypto::KdfStrength::Weak).unwrap();
    let pubs = again.publications(&info.key);
    assert_eq!(pubs.len(), 2);
    assert!(pubs.iter().all(|p| p.state == PublishState::Published));
    assert_eq!(
        again.publication_targets(&info.key),
        [PublishTarget::KeysOpenpgpOrg, PublishTarget::Hkp]
    );
    // Nur für eigene Schlüssel; Löschen nimmt den Stand mit.
    store.delete(&info.key).unwrap();
    assert!(store.publications(&info.key).is_empty());
    assert!(
        store
            .set_publication(&info.key, PublishTarget::Hkp, "", PublishState::Published)
            .is_err()
    );
}

#[test]
fn wkd_files_for_both_methods() {
    let dir = TempDir::new("wkd");
    let mut store = store(&dir);
    let info = generated(&mut store, "anna@example.org");
    store
        .add_openpgp_user_id(&info.key, &pw("geheim"), "Anna", "anna@work.example")
        .unwrap();
    let files = store.wkd_files(&info.key).unwrap();
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    let hash = franko_crypto::wkd_hash("anna");
    for p in [
        format!("openpgpkey.example.org/.well-known/openpgpkey/example.org/hu/{hash}"),
        "openpgpkey.example.org/.well-known/openpgpkey/example.org/policy".into(),
        format!("example.org/.well-known/openpgpkey/hu/{hash}"),
        "example.org/.well-known/openpgpkey/policy".into(),
        format!("work.example/.well-known/openpgpkey/hu/{hash}"),
    ] {
        assert!(paths.contains(&p.as_str()), "{p} fehlt in {paths:?}");
    }
    // Je Domain nur die passende User-ID.
    let hu = &files
        .iter()
        .find(|f| f.path == format!("example.org/.well-known/openpgpkey/hu/{hash}"))
        .unwrap()
        .data;
    assert!(franko_crypto::has_key_for(hu, "anna@example.org"));
    assert!(!franko_crypto::has_key_for(hu, "anna@work.example"));

    if tool("gpg-wks-client", "--version")
        && let Some(gpg) = Gpg::new()
    {
        // gpg-wks-client legt dieselbe Datei an (erweiterte Methode, Verzeichnis = openpgpkey).
        gpg.import(store.export_openpgp_public(&info.key).unwrap().as_bytes());
        let pubkey = gpg.write("anna.pub", hu);
        let out_dir = gpg.dir.path().join("wkd");
        std::fs::create_dir_all(&out_dir).unwrap();
        let out = Command::new("gpg-wks-client")
            .env("GNUPGHOME", gpg.dir.path())
            .env("LC_ALL", "C")
            .args([
                "-C",
                path(&out_dir),
                "--install-key",
                path(&pubkey),
                "anna@example.org",
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            out_dir.join(format!("example.org/hu/{hash}")).exists(),
            "{:?}",
            std::fs::read_dir(&out_dir).unwrap().collect::<Vec<_>>()
        );
        let printed = Command::new("gpg-wks-client")
            .env("GNUPGHOME", gpg.dir.path())
            .args(["--print-wkd-hash", "anna@example.org"])
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&printed.stdout).starts_with(&hash));
    }
}

#[test]
fn setup_message_moves_the_secret_key_to_another_profile() {
    let dir = TempDir::new("setup-a");
    let mut a = store(&dir);
    let info = generated(&mut a, "anna@example.org");
    let (code, payload) = a.setup_message(&info.key, &pw("geheim"), true).unwrap();
    assert!(payload.contains("Passphrase-Format: numeric9x4"));
    assert!(payload.contains(&format!("Passphrase-Begin: {}", &code[..2])));
    let mail = wks::setup_mail("anna@example.org", &payload, "Dein Schlüssel.", now());
    let text = String::from_utf8_lossy(&mail);
    assert!(text.contains("Autocrypt-Setup-Message: v1"));
    assert!(!text.contains("PRIVATE KEY"));
    assert!(!text.contains(code.as_str()));

    let (found, begin) = wks::setup_payload(&mail).unwrap();
    assert_eq!(begin.as_deref(), Some(&code[..2]));
    let dir_b = TempDir::new("setup-b");
    let mut b = store(&dir_b);
    // Falscher Code: Fehler, kein Absturz, nichts übernommen.
    let mut wrong = code.to_string().into_bytes();
    wrong[0] = if wrong[0] == b'1' { b'2' } else { b'1' };
    assert_eq!(
        b.import_setup_message(&found, std::str::from_utf8(&wrong).unwrap(), &pw("neu"))
            .unwrap_err(),
        CryptoError::WrongPassphrase
    );
    assert_eq!(
        b.import_setup_message(&found, "12", &pw("neu"))
            .unwrap_err(),
        CryptoError::WrongPassphrase
    );
    assert!(b.own_keys().is_empty());
    // So getippt, wie er auf dem anderen Gerät steht: mit Leerzeichen statt Strichen.
    let typed = code.replace('-', " ");
    let imported = b.import_setup_message(&found, &typed, &pw("neu")).unwrap();
    assert_eq!(imported.key, info.key);
    assert!(imported.has_secret);
    assert!(b.unlock(&info.key, &pw("neu")).is_ok());
    assert!(b.revocation_certificate(&info.key).is_ok());
    // Auf der Platte nur geschützt.
    let sec = std::fs::read_to_string(
        dir_b
            .path()
            .join(format!("openpgp/{}.sec.asc", info.key.fingerprint)),
    )
    .unwrap();
    assert!(!sec.contains(code.as_str()));

    if let Some(gpg) = Gpg::new() {
        // Andere Programme (Thunderbird, Delta Chat) entschlüsseln das wie GnuPG.
        let p = gpg.write("setup.asc", found.as_bytes());
        let out = Command::new("gpg")
            .env("GNUPGHOME", gpg.dir.path())
            .args([
                "--batch",
                "--pinentry-mode",
                "loopback",
                "--passphrase",
                code.as_str(),
                "--decrypt",
                path(&p),
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let plain = String::from_utf8_lossy(&out.stdout);
        assert!(plain.contains("-----BEGIN PGP PRIVATE KEY BLOCK-----"));
        assert!(plain.contains("Autocrypt-Prefer-Encrypt: mutual"));
    }
}

/// Web Key Service gegen `gpg-wks-server` (lokal statt im Docker-Container, siehe M17 „Offene
/// Punkte“): Einreichung, Bestätigungsanfrage, Antwort; danach liegt der Schlüssel im WKD.
#[test]
fn web_key_service_with_gpg_wks_server() {
    if cfg!(windows) || !tool("gpg-wks-server", "--version") || !tool("gpg", "--version") {
        return;
    }
    let server = TempDir::short("wks");
    let home = server.path().join("gnupg");
    let top = server.path().join("wks");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(top.join("example.org")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::set_permissions(&top, std::fs::Permissions::from_mode(0o750)).unwrap();
    }
    std::fs::write(top.join("example.org/policy"), b"").unwrap();
    let submission = "key-submission@example.org";
    std::fs::write(
        top.join("example.org/submission-address"),
        format!("{submission}\n"),
    )
    .unwrap();
    let gpg = |args: &[&str]| {
        let out = Command::new("gpg")
            .env("GNUPGHOME", &home)
            .env("LC_ALL", "C")
            .args([
                "--batch",
                "--yes",
                "--pinentry-mode",
                "loopback",
                "--passphrase",
                "",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    };
    gpg(&[
        "--quick-gen-key",
        submission,
        "future-default",
        "default",
        "never",
    ]);
    // Legt `pending/` und `hu/` an.
    let listed = Command::new("gpg-wks-server")
        .env("GNUPGHOME", &home)
        .args(["-C", path(&top), "--list-domains"])
        .output()
        .unwrap();
    assert!(
        listed.status.success(),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    let server_key = gpg(&["--export", submission]);
    let wks_server = |mail: &[u8]| {
        let input = server.path().join("in.eml");
        let output = server.path().join("out.eml");
        let _ = std::fs::remove_file(&output);
        std::fs::write(&input, mail).unwrap();
        let out = Command::new("gpg-wks-server")
            .env("GNUPGHOME", &home)
            .env("LC_ALL", "C")
            .args([
                "-C",
                path(&top),
                "--from",
                submission,
                "-o",
                path(&output),
                "--receive",
            ])
            .stdin(std::fs::File::open(&input).unwrap())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "gpg-wks-server: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        std::fs::read(&output).ok()
    };

    let dir = TempDir::new("wks-client");
    let mut store = store(&dir);
    let info = generated(&mut store, "anna@example.org");
    let key = store
        .publishable_key(&info.key, &["anna@example.org".into()])
        .unwrap();
    let mail =
        wks::wks_submission("anna@example.org", submission, &key, &server_key, now()).unwrap();
    assert!(!String::from_utf8_lossy(&mail).contains("PUBLIC KEY BLOCK"));
    store
        .set_wks_submitted(&info.key, "anna@example.org", submission)
        .unwrap();
    let request = wks_server(&mail).expect("Bestätigungsanfrage");

    // Franko entschlüsselt die Anfrage und erkennt sie.
    let unlocked = store.unlock(&info.key, &pw("geheim")).unwrap();
    let anchors = TrustAnchors::empty();
    let opened = open_message(
        &request,
        &mut store,
        &OpenContext {
            keys: &[&unlocked],
            anchors: &anchors,
            now: now(),
            offers: franko_core::settings::KeyOffers::Ask,
        },
    )
    .unwrap();
    // Ohne Schlüssel lässt sich der innere Teil nicht lesen.
    assert!(wks::wks_request(&opened.message, &[]).is_none());
    let req = wks::wks_request(&opened.message, &[&unlocked]).expect("confirmation-request");
    assert_eq!(req.sender, submission);
    assert_eq!(req.address, "anna@example.org");
    assert_eq!(req.fingerprint, info.key.fingerprint);
    assert_eq!(store.pending_wks(&req), Some(info.key.clone()));
    let mut forged = req.clone();
    forged.sender = "other@example.net".into();
    assert_eq!(store.pending_wks(&forged), None);

    let hash = franko_crypto::wkd_hash("anna");
    let published = top.join(format!("example.org/hu/{hash}"));
    assert!(!published.exists());
    let response = wks::wks_response("anna@example.org", &req, &server_key, now()).unwrap();
    let _ = wks_server(&response);
    let data = std::fs::read(&published).expect("im WKD veröffentlicht");
    assert!(franko_crypto::has_key_for(&data, "anna@example.org"));
    assert!(franko_crypto::has_fingerprint(&data, &info.key.fingerprint));
    gpgconf_kill(&home);
}

fn gpgconf_kill(home: &std::path::Path) {
    let _ = Command::new("gpgconf")
        .env("GNUPGHOME", home)
        .args(["--kill", "all"])
        .output();
}
