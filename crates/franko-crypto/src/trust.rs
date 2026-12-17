//! Vertrauen für S/MIME: Vertrauensanker (Wurzelzertifikate) und Kettenprüfung.
//!
//! Geprüft werden Aussteller (Name, Schlüsselkennungen), Signaturen der Kette, Gültigkeit der
//! Zwischenzertifikate und die CA-Eigenschaft. Sperrlisten und OCSP prüft Franko nicht (V1).

use crate::error::Result;
use crate::smime::{Cert, verify_cert_signature};

/// Höchstens so viele Zwischenzertifikate.
const MAX_DEPTH: usize = 8;

/// Vertrauensanker für S/MIME-Ketten.
#[derive(Clone, Default)]
pub struct TrustAnchors {
    certs: Vec<Cert>,
}

impl std::fmt::Debug for TrustAnchors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "TrustAnchors({})", self.certs.len())
    }
}

impl TrustAnchors {
    /// Keine Anker: nur ausdrücklich vertraute Zertifikate gelten (Tests, Fallback).
    pub fn empty() -> Self {
        Self::default()
    }

    /// Wurzelzertifikate des Systems über `rustls-native-certs`: Windows-Zertifikatsspeicher,
    /// macOS-Schlüsselbund, unter Linux das CA-Bündel der Distribution (`SSL_CERT_FILE`/
    /// `SSL_CERT_DIR` haben Vorrang). Unter Linux kommen die E-Mail-Bündel von p11-kit dazu,
    /// falls vorhanden – darin stehen CAs, die nur für S/MIME gelten. Nicht lesbare Zertifikate
    /// werden übersprungen.
    pub fn system() -> Self {
        let mut anchors = Self::default();
        let loaded = rustls_native_certs::load_native_certs();
        if !loaded.errors.is_empty() {
            tracing::warn!(
                errors = loaded.errors.len(),
                "Systemzertifikate teilweise nicht lesbar"
            );
        }
        for der in loaded.certs {
            if let Ok(c) = Cert::from_der(der.as_ref()) {
                anchors.push(c);
            }
        }
        #[cfg(target_os = "linux")]
        for path in [
            "/etc/ca-certificates/extracted/email-ca-bundle.pem",
            "/etc/pki/ca-trust/extracted/pem/email-ca-bundle.pem",
        ] {
            if let Ok(data) = std::fs::read(path) {
                let _ = anchors.add(&data);
            }
        }
        tracing::debug!(count = anchors.certs.len(), "Vertrauensanker geladen");
        anchors
    }

    /// Fügt Zertifikate hinzu (PEM, auch mehrere, oder ein DER-Zertifikat); liefert die Anzahl.
    pub fn add(&mut self, data: &[u8]) -> Result<usize> {
        let certs = Cert::parse_many(data)?;
        let n = certs.len();
        for c in certs {
            self.push(c);
        }
        Ok(n)
    }

    pub(crate) fn push(&mut self, c: Cert) {
        if !self.certs.iter().any(|a| a.der == c.der) {
            self.certs.push(c);
        }
    }

    pub fn len(&self) -> usize {
        self.certs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.certs.is_empty()
    }

    pub(crate) fn certs(&self) -> &[Cert] {
        &self.certs
    }
}

/// Endet die Kette von `leaf` (über Zertifikate aus `pool`) bei einem Anker? `leaf` selbst darf
/// abgelaufen sein (das meldet die Prüfung getrennt); Zwischenzertifikate und Anker nicht.
pub(crate) fn chain_trusted(leaf: &Cert, pool: &[Cert], anchors: &[Cert], now: i64) -> bool {
    walk(leaf, pool, anchors, now, 0)
}

fn is_anchor(c: &Cert, anchors: &[Cert]) -> bool {
    anchors.iter().any(|a| {
        a.der == c.der
            || (a.cert.tbs_certificate.subject == c.cert.tbs_certificate.subject
                && a.cert.tbs_certificate.subject_public_key_info
                    == c.cert.tbs_certificate.subject_public_key_info)
    })
}

fn time_ok(c: &Cert, now: i64) -> bool {
    c.not_before() <= now && now <= c.not_after()
}

/// Kann `issuer` den Aussteller von `c` stellen (Name, Schlüsselkennung)?
fn could_issue(c: &Cert, issuer: &Cert) -> bool {
    if c.cert.tbs_certificate.issuer != issuer.cert.tbs_certificate.subject {
        return false;
    }
    match (c.authority_key_id(), issuer.subject_key_id()) {
        (Some(a), Some(s)) => a == s,
        _ => true,
    }
}

fn walk(c: &Cert, pool: &[Cert], anchors: &[Cert], now: i64, depth: usize) -> bool {
    if is_anchor(c, anchors) {
        return true;
    }
    if depth >= MAX_DEPTH {
        return false;
    }
    if anchors
        .iter()
        .any(|a| could_issue(c, a) && time_ok(a, now) && verify_cert_signature(c, a))
    {
        return true;
    }
    pool.iter().any(|p| {
        p.der != c.der
            && p.is_ca()
            && could_issue(c, p)
            && time_ok(p, now)
            && verify_cert_signature(c, p)
            && walk(p, pool, anchors, now, depth + 1)
    })
}

/// Sucht die Kette über `leaf` (ohne `leaf`, ohne Anker) – für das Mitschicken beim Signieren.
pub(crate) fn chain_for(leaf: &Cert, pool: &[Cert]) -> Vec<Cert> {
    let mut out: Vec<Cert> = Vec::new();
    let mut cur = leaf.clone();
    for _ in 0..MAX_DEPTH {
        if cur.self_issued() {
            break;
        }
        let Some(next) = pool.iter().find(|p| {
            p.der != cur.der
                && p.is_ca()
                && could_issue(&cur, p)
                && verify_cert_signature(&cur, p)
                && !out.iter().any(|o| o.der == p.der)
        }) else {
            break;
        };
        out.push(next.clone());
        cur = next.clone();
    }
    out
}
