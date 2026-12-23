//! Gemeinsames für die Integrationstests: Fixtures, temporäre Ablagen.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::Command;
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

// ------------------------------------------------------------------------------------------------
// Werkzeuge

pub fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

pub fn write(dir: &TempDir, name: &str, data: &[u8]) -> PathBuf {
    let p = dir.path().join(name);
    std::fs::write(&p, data).unwrap();
    p
}

/// Der erste ASCII-Armor-Block mit diesem Namen.
pub fn armor(data: &[u8], label: &str) -> String {
    let text = String::from_utf8_lossy(data);
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let start = text.find(&begin).unwrap();
    let stop = text[start..].find(&end).unwrap() + start + end.len();
    format!("{}\n", &text[start..stop])
}

/// GnuPG mit eigenem, temporärem Schlüsselbund.
pub struct Gpg {
    pub dir: TempDir,
}

impl Gpg {
    pub fn new() -> Option<Self> {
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

    pub fn write(&self, name: &str, data: &[u8]) -> PathBuf {
        write(&self.dir, name, data)
    }

    /// Führt gpg aus; liefert die Statuszeilen (`[GNUPG:] …`) und Meldungen.
    pub fn run(&self, args: &[&str]) -> String {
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
    pub fn stdout(&self, args: &[&str]) -> String {
        let out = Command::new("gpg")
            .env("GNUPGHOME", self.dir.path())
            .env("LC_ALL", "C")
            .args(["--batch", "--no-tty"])
            .args(args)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    pub fn import(&self, data: &[u8]) {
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
