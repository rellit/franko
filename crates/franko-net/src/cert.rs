//! Angaben zu einem Server-Zertifikat für den Vertrauens-Dialog.

use std::fmt;

use franko_core::account::CertFingerprint;
use rustls::CertificateError;
use rustls::pki_types::CertificateDer;
use sha2::{Digest, Sha256};
use x509_cert::Certificate;
use x509_cert::der::Decode;

/// SHA-256 über das DER-kodierte Zertifikat.
pub fn fingerprint(cert: &CertificateDer<'_>) -> CertFingerprint {
    let digest: [u8; 32] = Sha256::digest(cert.as_ref()).into();
    CertFingerprint::from_sha256(&digest)
}

/// Warum ein Zertifikat abgelehnt wurde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CertProblem {
    Expired,
    NotYetValid,
    WrongHost,
    SelfSigned,
    UnknownIssuer,
    Revoked,
    Other(String),
}

impl fmt::Display for CertProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CertProblem::Expired => f.write_str("abgelaufen"),
            CertProblem::NotYetValid => f.write_str("noch nicht gültig"),
            CertProblem::WrongHost => f.write_str("ausgestellt für einen anderen Servernamen"),
            CertProblem::SelfSigned => f.write_str("selbstsigniert"),
            CertProblem::UnknownIssuer => f.write_str("unbekannter Aussteller"),
            CertProblem::Revoked => f.write_str("widerrufen"),
            CertProblem::Other(detail) => write!(f, "ungültig ({detail})"),
        }
    }
}

impl CertProblem {
    pub(crate) fn from_error(error: &rustls::Error, cert: &CertificateDer<'_>) -> Self {
        match error {
            rustls::Error::InvalidCertificate(e) => match e {
                CertificateError::Expired | CertificateError::ExpiredContext { .. } => {
                    CertProblem::Expired
                }
                CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. } => {
                    CertProblem::NotYetValid
                }
                CertificateError::NotValidForName
                | CertificateError::NotValidForNameContext { .. } => CertProblem::WrongHost,
                CertificateError::Revoked => CertProblem::Revoked,
                CertificateError::UnknownIssuer => {
                    if is_self_signed(cert) {
                        CertProblem::SelfSigned
                    } else {
                        CertProblem::UnknownIssuer
                    }
                }
                _ if is_self_signed(cert) => CertProblem::SelfSigned,
                other => CertProblem::Other(format!("{other:?}")),
            },
            _ if is_self_signed(cert) => CertProblem::SelfSigned,
            other => CertProblem::Other(other.to_string()),
        }
    }
}

fn is_self_signed(cert: &CertificateDer<'_>) -> bool {
    Certificate::from_der(cert.as_ref())
        .map(|c| c.tbs_certificate.subject == c.tbs_certificate.issuer)
        .unwrap_or(false)
}

/// Inhalt des Dialogs „Zertifikat nicht vertrauenswürdig“.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CertInfo {
    pub problem: CertProblem,
    pub subject: String,
    pub issuer: String,
    /// Gültig ab / bis als `JJJJ-MM-TT` (UTC).
    pub not_before: String,
    pub not_after: String,
    pub fingerprint: CertFingerprint,
}

impl CertInfo {
    pub fn parse(cert: &CertificateDer<'_>, problem: CertProblem) -> Self {
        let fingerprint = fingerprint(cert);
        match Certificate::from_der(cert.as_ref()) {
            Ok(c) => {
                let tbs = &c.tbs_certificate;
                CertInfo {
                    problem,
                    subject: tbs.subject.to_string(),
                    issuer: tbs.issuer.to_string(),
                    not_before: date(tbs.validity.not_before.to_unix_duration().as_secs()),
                    not_after: date(tbs.validity.not_after.to_unix_duration().as_secs()),
                    fingerprint,
                }
            }
            Err(_) => CertInfo {
                problem,
                subject: "(nicht lesbar)".into(),
                issuer: "(nicht lesbar)".into(),
                not_before: String::new(),
                not_after: String::new(),
                fingerprint,
            },
        }
    }
}

/// Unix-Sekunden → `JJJJ-MM-TT` (UTC), ohne Zeit-Crate (Algorithmus nach H. Hinnant).
pub(crate) fn date(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(951_782_400), "2000-02-29");
        assert_eq!(date(1_796_947_200), "2026-12-11");
        assert_eq!(date(1_796_947_200 + 86_400), "2026-12-12");
    }
}
