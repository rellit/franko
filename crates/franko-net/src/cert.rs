//! Angaben zu einem Server-Zertifikat für den Vertrauens-Dialog.

use std::fmt;

use franko_core::account::CertFingerprint;
use franko_core::i18n::{tr, trf};
use rustls::CertificateError;
use rustls::pki_types::{CertificateDer, UnixTime};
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
            CertProblem::Expired => f.write_str(tr("abgelaufen")),
            CertProblem::NotYetValid => f.write_str(tr("noch nicht gültig")),
            CertProblem::WrongHost => f.write_str(tr("ausgestellt für einen anderen Servernamen")),
            CertProblem::SelfSigned => f.write_str(tr("selbstsigniert")),
            CertProblem::UnknownIssuer => f.write_str(tr("unbekannter Aussteller")),
            CertProblem::Revoked => f.write_str(tr("widerrufen")),
            CertProblem::Other(detail) => {
                f.write_str(&trf("ungültig ({detail})", &[("detail", detail)]))
            }
        }
    }
}

impl CertProblem {
    /// Ordnet den Fehler des Prüfers ein. Nicht zugeordnete Fehler werden über die Gültigkeit
    /// des Zertifikats zum Zeitpunkt `now` erklärt: Der Prüfer unter macOS meldet etwa ein
    /// abgelaufenes Zertifikat nur als allgemeinen Fehler mit OSStatus-Code (-67818).
    pub(crate) fn from_error(
        error: &rustls::Error,
        cert: &CertificateDer<'_>,
        now: UnixTime,
    ) -> Self {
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
                other => Self::fallback(cert, now, format!("{other:?}")),
            },
            other => Self::fallback(cert, now, other.to_string()),
        }
    }

    fn fallback(cert: &CertificateDer<'_>, now: UnixTime, detail: String) -> Self {
        if let Some(problem) = validity_problem(cert, now) {
            problem
        } else if is_self_signed(cert) {
            CertProblem::SelfSigned
        } else {
            CertProblem::Other(detail)
        }
    }
}

/// `Expired` oder `NotYetValid`, wenn `now` außerhalb der Gültigkeit liegt.
fn validity_problem(cert: &CertificateDer<'_>, now: UnixTime) -> Option<CertProblem> {
    let c = Certificate::from_der(cert.as_ref()).ok()?;
    let validity = &c.tbs_certificate.validity;
    let now = now.as_secs();
    if now > validity.not_after.to_unix_duration().as_secs() {
        Some(CertProblem::Expired)
    } else if now < validity.not_before.to_unix_duration().as_secs() {
        Some(CertProblem::NotYetValid)
    } else {
        None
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
                subject: tr("(nicht lesbar)").into(),
                issuer: tr("(nicht lesbar)").into(),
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

    /// So meldet der Prüfer unter macOS ein abgelaufenes Zertifikat.
    fn unmapped_error() -> rustls::Error {
        rustls::Error::InvalidCertificate(CertificateError::Other(rustls::OtherError(
            std::sync::Arc::new(std::io::Error::other(
                "“expired” certificate is expired: -67818",
            )),
        )))
    }

    #[test]
    fn unmapped_errors_are_explained_by_validity() {
        use crate::testing::cert;
        let now = UnixTime::now();
        let e = unmapped_error();
        assert_eq!(
            CertProblem::from_error(&e, &cert("expired"), now),
            CertProblem::Expired
        );
        assert_eq!(
            CertProblem::from_error(
                &e,
                &cert("server-a"),
                UnixTime::since_unix_epoch(Default::default())
            ),
            CertProblem::NotYetValid
        );
        assert_eq!(
            CertProblem::from_error(&e, &cert("self-signed"), now),
            CertProblem::SelfSigned
        );
        assert!(matches!(
            CertProblem::from_error(&e, &cert("server-a"), now),
            CertProblem::Other(d) if d.contains("-67818")
        ));
    }
}
