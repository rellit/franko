//! DNS-SRV nach RFC 6186 (`_imaps._tcp`, `_imap._tcp`, `_submissions._tcp`, `_submission._tcp`)
//! und RFC 8314 (implizites TLS bevorzugt).

use franko_core::account::Security;

/// Ein SRV-Eintrag, wie ihn der Resolver liefert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub priority: u16,
    pub weight: u16,
    pub port: u16,
    /// Zielname, ggf. mit Punkt am Ende; „.“ heißt „Dienst gibt es nicht“.
    pub target: String,
}

/// Abzufragende Namen je Protokoll, beste zuerst, mit der zugehörigen Verbindungssicherheit.
pub fn names(domain: &str, imap: bool) -> [(String, Security); 2] {
    if imap {
        [
            (format!("_imaps._tcp.{domain}"), Security::Tls),
            (format!("_imap._tcp.{domain}"), Security::StartTls),
        ]
    } else {
        [
            (format!("_submissions._tcp.{domain}"), Security::Tls),
            (format!("_submission._tcp.{domain}"), Security::StartTls),
        ]
    }
}

/// Bester Eintrag: niedrigste Priorität, dann höchstes Gewicht. `None`, wenn der Dienst laut DNS
/// nicht angeboten wird (Ziel „.“) oder es keine Einträge gibt.
pub fn best(records: &[Record]) -> Option<(String, u16)> {
    if records
        .iter()
        .any(|r| r.target == "." || r.target.is_empty())
        && records.len() == 1
    {
        return None;
    }
    records
        .iter()
        .filter(|r| r.target != "." && !r.target.is_empty() && r.port > 0)
        .min_by_key(|r| (r.priority, std::cmp::Reverse(r.weight)))
        .map(|r| (r.target.trim_end_matches('.').to_ascii_lowercase(), r.port))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(priority: u16, weight: u16, port: u16, target: &str) -> Record {
        Record {
            priority,
            weight,
            port,
            target: target.into(),
        }
    }

    #[test]
    fn lowest_priority_then_highest_weight() {
        let r = [
            rec(10, 5, 993, "b.example."),
            rec(0, 1, 993, "c.example."),
            rec(0, 9, 993, "A.example."),
        ];
        assert_eq!(best(&r), Some(("a.example".into(), 993)));
    }

    #[test]
    fn dot_means_no_service() {
        assert_eq!(best(&[rec(0, 0, 0, ".")]), None);
        assert_eq!(best(&[]), None);
    }

    #[test]
    fn names_prefer_implicit_tls() {
        let n = names("example.org", false);
        assert_eq!(n[0].0, "_submissions._tcp.example.org");
        assert_eq!(n[0].1, Security::Tls);
        assert_eq!(names("example.org", true)[1].1, Security::StartTls);
    }
}
