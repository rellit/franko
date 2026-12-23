//! Treffer aus Schlüsselverzeichnissen (ADR 0023 §4): nach Adresse sofort angenommen, nach
//! Fingerabdruck nur angeboten und nur mit genau diesem Fingerabdruck; Termine fürs
//! regelmäßige Aktualisieren nur für angenommene fremde Schlüssel.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use franko_core::keyrefresh;
use franko_core::settings::KeyDirectory;
use franko_crypto::{KeySource, KeyStore, Received};

const ED: &str = "ed@example.org";

/// Fingerabdruck eines Schlüssels (über eine Wegwerf-Ablage).
fn fingerprint(data: &[u8]) -> String {
    let dir = TempDir::new("fpr");
    let mut store = common::store(&dir);
    store.import_openpgp(data).unwrap()[0]
        .key
        .fingerprint
        .clone()
}

/// Fingerabdruck des ersten Unterschlüssels (die Ablage zeigt nur den Primärschlüssel).
fn subkey_fingerprint(data: &[u8]) -> String {
    use pgp::composed::{Deserializable, SignedPublicKey};
    use pgp::types::KeyDetails;
    let (key, _) = SignedPublicKey::from_armor_single(std::io::Cursor::new(data)).unwrap();
    let fp = key.public_subkeys[0].key.fingerprint();
    fp.as_bytes().iter().map(|b| format!("{b:02X}")).collect()
}

/// Ein zweiter, anderer Schlüssel für dieselbe Adresse.
fn other_key_for(email: &str) -> Vec<u8> {
    let dir = TempDir::new("other");
    let mut store = common::store(&dir);
    let info = store
        .generate_openpgp("Andere", email, &pw("geheim"))
        .unwrap();
    store.export_openpgp_public(&info.key).unwrap().into_bytes()
}

#[test]
fn hits_by_address_are_accepted_right_away() {
    let ed = fixture("pgp-ed.pub.asc");
    for directory in [
        KeyDirectory::Wkd,
        KeyDirectory::Dane,
        KeyDirectory::KeysOpenpgpOrg,
        KeyDirectory::Mailvelope,
    ] {
        let dir = TempDir::new("by-address");
        let mut store = common::store(&dir);
        assert_eq!(
            store.import_by_address(ED, &ed, directory).unwrap(),
            Received::Accepted,
            "{directory:?}"
        );
        let record = store.tofu(ED).unwrap();
        assert_eq!(record.source, KeySource::from(directory));
        assert_eq!(record.fingerprint, fingerprint(&ed));
        assert_eq!(
            store.import_by_address(ED, &ed, directory).unwrap(),
            Received::Updated,
            "derselbe Schlüssel wird zusammengeführt"
        );
    }
}

#[test]
fn address_hits_keep_only_that_address_and_never_replace_silently() {
    let dir = TempDir::new("by-address-rules");
    let mut store = common::store(&dir);
    // Nur die User-ID der gesuchten Adresse bleibt; ohne sie ist es kein Treffer.
    let multi = fixture("pgp-multi.pub.asc");
    assert_eq!(
        store
            .import_by_address("zweit@example.org", &multi, KeyDirectory::KeysOpenpgpOrg)
            .unwrap(),
        Received::Accepted
    );
    let info = store
        .find_for(franko_crypto::Method::OpenPgp, "zweit@example.org")
        .unwrap();
    assert_eq!(info.emails, ["zweit@example.org"]);
    assert!(store.tofu("multi@example.org").is_none());
    assert_eq!(
        store
            .import_by_address("fremd@example.org", &multi, KeyDirectory::Wkd)
            .unwrap(),
        Received::Nothing
    );

    // Ein anderer Schlüssel für eine Adresse mit tauglichem angenommenem Schlüssel: nur Angebot.
    let ed = fixture("pgp-ed.pub.asc");
    store.import_by_address(ED, &ed, KeyDirectory::Wkd).unwrap();
    let other = other_key_for(ED);
    assert_eq!(
        store
            .import_by_address(ED, &other, KeyDirectory::KeysOpenpgpOrg)
            .unwrap(),
        Received::Offered
    );
    assert_eq!(store.tofu(ED).unwrap().fingerprint, fingerprint(&ed));
    let offer = store.offer_for(ED).unwrap().clone();
    assert_eq!(offer.fingerprint, fingerprint(&other));
    assert_eq!(offer.source, KeySource::KeysOpenpgpOrg);

    // Abgelehnt bleibt abgelehnt, auch wenn ein Verzeichnis ihn liefert.
    store.reject_offer(ED, &offer.fingerprint).unwrap();
    assert_eq!(
        store
            .import_by_address(ED, &other, KeyDirectory::Wkd)
            .unwrap(),
        Received::Nothing
    );
}

#[test]
fn address_hit_replaces_a_revoked_key() {
    let dir = TempDir::new("by-address-stale");
    let mut store = common::store(&dir);
    const UPDATE: &str = "update@example.org";
    store
        .import_by_address(UPDATE, &fixture("pgp-update-v2.pub.asc"), KeyDirectory::Wkd)
        .unwrap();
    // Derselbe Schlüssel, inzwischen widerrufen: zusammengeführt.
    assert_eq!(
        store
            .import_by_address(
                UPDATE,
                &fixture("pgp-update-revoked.pub.asc"),
                KeyDirectory::Wkd
            )
            .unwrap(),
        Received::Updated
    );
    let new = other_key_for(UPDATE);
    assert_eq!(
        store
            .import_by_address(UPDATE, &new, KeyDirectory::Wkd)
            .unwrap(),
        Received::Accepted,
        "ein widerrufener Schlüssel taugt nicht mehr und wird ersetzt"
    );
    assert_eq!(store.tofu(UPDATE).unwrap().fingerprint, fingerprint(&new));
}

#[test]
fn hits_by_fingerprint_are_offers_and_must_match_exactly() {
    let dir = TempDir::new("by-fingerprint");
    let mut store = common::store(&dir);
    let ed = fixture("pgp-ed.pub.asc");
    let fpr = fingerprint(&ed);
    let rsa = fingerprint(&fixture("pgp-rsa.pub.asc"));
    let emails = [ED.to_owned()];

    // Anderer Fingerabdruck: verworfen, nichts gespeichert.
    assert!(
        store
            .import_by_fingerprint(&rsa, &emails, &ed, KeyDirectory::Hkp)
            .is_err()
    );
    assert!(store.list().is_empty());

    // Keine User-ID für die gesuchte Adresse: nichts.
    assert_eq!(
        store
            .import_by_fingerprint(
                &fpr,
                &["jemand@example.org".to_owned()],
                &ed,
                KeyDirectory::Hkp
            )
            .unwrap(),
        Received::Nothing
    );
    assert!(store.list().is_empty());

    // Passt: nur angeboten (Fingerabdruck klein und mit Leerzeichen geht auch).
    let spaced: String = fpr
        .to_ascii_lowercase()
        .as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(
        store
            .import_by_fingerprint(&spaced, &emails, &ed, KeyDirectory::Hkp)
            .unwrap(),
        Received::Offered
    );
    assert!(store.tofu(ED).is_none(), "nicht angenommen");
    let offer = store.offer_for(ED).unwrap();
    assert_eq!(offer.fingerprint, fpr);
    assert_eq!(offer.source, KeySource::Hkp);

    // Ein Unterschlüssel-Fingerabdruck (wie in Signaturen) findet den ganzen Schlüssel.
    let dir2 = TempDir::new("by-subkey");
    let mut other = common::store(&dir2);
    let sub = subkey_fingerprint(&ed);
    assert_ne!(sub, fpr);
    assert!(franko_crypto::has_fingerprint(&ed, &sub));
    assert_eq!(
        other
            .import_by_fingerprint(&sub, &emails, &ed, KeyDirectory::KeysOpenpgpOrg)
            .unwrap(),
        Received::Offered
    );
    assert_eq!(
        other.offer_for(ED).unwrap().fingerprint,
        fpr,
        "Primärschlüssel"
    );

    // Bekannt und angenommen: Aktualisierung.
    store.accept_offer(ED, &fpr).unwrap();
    assert_eq!(
        store
            .import_by_fingerprint(&fpr, &[], &ed, KeyDirectory::KeysOpenpgpOrg)
            .unwrap(),
        Received::Updated
    );
}

#[test]
fn refresh_dates_only_for_accepted_foreign_keys() {
    let dir = TempDir::new("refresh");
    let now = NOW;
    let mut spread = 0.25;
    let mut next = || {
        spread = (spread + 0.3) % 1.0;
        spread
    };
    let ed_fpr;
    {
        let mut store = common::store(&dir);
        store
            .generate_openpgp("Ich", "ich@example.org", &pw("geheim"))
            .unwrap();
        store
            .import_by_address(ED, &fixture("pgp-ed.pub.asc"), KeyDirectory::Wkd)
            .unwrap();
        ed_fpr = store.tofu(ED).unwrap().fingerprint.clone();
        // Nur angeboten: nicht aktualisieren.
        let rsa = fixture("pgp-rsa.pub.asc");
        store
            .import_by_fingerprint(
                &fingerprint(&rsa),
                &["rsa@example.org".to_owned()],
                &rsa,
                KeyDirectory::Hkp,
            )
            .unwrap();
        // Angenommen, aber widerrufen: nicht aktualisieren.
        store
            .import_openpgp(&fixture("pgp-update-revoked.pub.asc"))
            .unwrap();
        // Angenommen per Import (nicht WKD): nach Fingerabdruck.
        store.import_openpgp(&fixture("pgp-multi.pub.asc")).unwrap();

        let list = store.refresh_candidates(now, &mut next).unwrap();
        let fprs: Vec<&str> = list.iter().map(|c| c.fingerprint.as_str()).collect();
        assert_eq!(list.len(), 2, "{list:?}");
        let ed = list.iter().find(|c| c.fingerprint == ed_fpr).unwrap();
        assert!(ed.via_wkd);
        assert_eq!(ed.email, ED);
        let multi = list.iter().find(|c| c.fingerprint != ed_fpr).unwrap();
        assert!(!multi.via_wkd, "{fprs:?}");
        for c in &list {
            assert!(
                (now + keyrefresh::MIN..=now + keyrefresh::MAX).contains(&c.due),
                "gestreut innerhalb einer Woche: {c:?}"
            );
        }
        assert_ne!(list[0].due, list[1].due, "verschiedene Termine");
    }
    // Termine bleiben über einen Neustart; nach dem Abruf gibt es einen neuen.
    let mut store = KeyStore::open_with(dir.path(), franko_crypto::KdfStrength::Weak).unwrap();
    let before = store.refresh_candidates(now, &mut || 0.0).unwrap();
    let due = before.iter().find(|c| c.fingerprint == ed_fpr).unwrap().due;
    let later = due + 60;
    store.refreshed(&ed_fpr, later, 0.5).unwrap();
    let after = store.refresh_candidates(later, &mut || 0.0).unwrap();
    let due2 = after.iter().find(|c| c.fingerprint == ed_fpr).unwrap().due;
    assert_eq!(due2, keyrefresh::next_due(later, 0.5));
}
