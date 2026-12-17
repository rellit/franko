//! Gemeinsames für die Integrationstests: Fixtures, temporäre Ablagen.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use franko_core::secret::Secret;
use franko_crypto::{KdfStrength, KeyInfo, KeyStore, TrustAnchors, UnlockedKey};

/// Prüfzeitpunkt der Tests: 15. Januar 2027 (die Fixtures stammen vom 17. Dezember 2026).
pub const NOW: i64 = 1_800_000_000;

/// Passphrase aller Fixture-Schlüssel.
pub const PW: &str = "franko-test";

pub fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/crypto")
}

pub fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

pub fn pw(s: &str) -> Secret {
    Secret::new(s)
}

/// Ein Ordner, der beim Verlassen gelöscht wird.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> Self {
        Self::under(&std::env::temp_dir(), name)
    }

    /// Mit kurzem Pfad: Der Socket des gpg-agent darf nur gut 100 Zeichen lang sein, und unter
    /// macOS liegt `temp_dir()` tief unter /var/folders.
    pub fn short(name: &str) -> Self {
        let tmp = Path::new("/tmp");
        if cfg!(unix) && tmp.is_dir() {
            Self::under(tmp, name)
        } else {
            Self::new(name)
        }
    }

    fn under(base: &Path, name: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let dir = base.join(format!(
            "franko-crypto-test-{name}-{}-{n}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Neue Ablage mit schneller Passphrasen-Ableitung.
pub fn store(dir: &TempDir) -> KeyStore {
    KeyStore::open_with(dir.path(), KdfStrength::Weak).unwrap()
}

/// Fixture-Schlüssel von GnuPG als eigenen Schlüssel importieren (neue Passphrase `geheim`).
pub fn import_pgp_secret(store: &mut KeyStore, name: &str) -> KeyInfo {
    store
        .import_openpgp_secret(&fixture(name), &pw(PW), &pw("geheim"))
        .unwrap()
}

/// Alice' PKCS#12 (modern) als eigenes Zertifikat importieren (neue Passphrase `geheim`).
pub fn import_alice(store: &mut KeyStore) -> KeyInfo {
    store
        .import_pkcs12(&fixture("smime-alice.p12"), &pw(PW), &pw("geheim"))
        .unwrap()
}

pub fn unlock(store: &KeyStore, info: &KeyInfo) -> UnlockedKey {
    store.unlock(&info.key, &pw("geheim")).unwrap()
}

/// Vertrauensanker nur mit der Test-CA.
pub fn test_ca() -> TrustAnchors {
    let mut anchors = TrustAnchors::empty();
    anchors.add(&fixture("smime-ca.crt")).unwrap();
    anchors
}

/// Ist ein Kommandozeilenwerkzeug da? Sonst meldet der Test, dass er übersprungen wird.
pub fn tool(name: &str, arg: &str) -> bool {
    let ok = std::process::Command::new(name)
        .arg(arg)
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        // In CI (Linux) sind die Werkzeuge installiert; fehlen sie dort, ist das ein Fehler.
        assert!(
            std::env::var_os("FRANKO_REQUIRE_INTEROP").is_none(),
            "{name} fehlt, FRANKO_REQUIRE_INTEROP ist gesetzt"
        );
        eprintln!("{name} nicht gefunden – Interop-Prüfung übersprungen");
    }
    ok
}

pub fn contains(hay: &[u8], needle: &str) -> bool {
    hay.windows(needle.len()).any(|w| w == needle.as_bytes())
}
