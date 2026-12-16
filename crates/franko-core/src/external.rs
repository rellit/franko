//! Bilder-Regel (Konzept „Bilder und externe Inhalte“): Wann lädt Franko externe Inhalte einer
//! HTML-Mail automatisch?
//!
//! | Regel | automatisch geladen |
//! | --- | --- |
//! | Nie automatisch (Standard) | nur für freigegebene Absender/Domains („Immer für …“ in der Leiste) |
//! | Vertrauenswürdige Absender | zusätzlich für Adressen, an die man selbst geschrieben hat |
//! | Immer | für alle Mails |
//!
//! In der Spam-Rolle nie automatisch, auch nicht für freigegebene Absender.

use serde::{Deserialize, Serialize};

use crate::account::ImageRule;

/// Globale Regel für externe Inhalte.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExternalContent {
    #[default]
    Never,
    TrustedSenders,
    Always,
}

impl ImageRule {
    /// Regel eines Kontos: eigene oder die globale.
    pub fn resolve(self, global: ExternalContent) -> ExternalContent {
        match self {
            ImageRule::Global => global,
            ImageRule::Never => ExternalContent::Never,
            ImageRule::TrustedSenders => ExternalContent::TrustedSenders,
            ImageRule::Always => ExternalContent::Always,
        }
    }
}

/// Freigaben aus der Hinweisleiste („Immer für diesen Absender“, „Immer für diese Domain“).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Approved {
    /// Adressen, klein geschrieben.
    pub senders: Vec<String>,
    /// Domains, klein geschrieben, ohne `@`.
    pub domains: Vec<String>,
}

/// Domain einer Adresse (`anna@Beispiel.de` → `beispiel.de`).
pub fn domain_of(address: &str) -> Option<String> {
    let (_, domain) = address.trim().rsplit_once('@')?;
    let domain = domain.trim().trim_end_matches('>').to_lowercase();
    (!domain.is_empty()).then_some(domain)
}

fn normalize(address: &str) -> String {
    address
        .trim()
        .trim_start_matches('<')
        .trim_end_matches('>')
        .to_lowercase()
}

impl Approved {
    /// Ist dieser Absender (oder seine Domain) freigegeben?
    pub fn allows(&self, address: &str) -> bool {
        let address = normalize(address);
        if self.senders.contains(&address) {
            return true;
        }
        domain_of(&address).is_some_and(|domain| {
            self.domains
                .iter()
                .any(|d| domain == *d || domain.ends_with(&format!(".{d}")))
        })
    }

    /// Gibt eine Adresse frei; `false`, wenn sie schon freigegeben war.
    pub fn add_sender(&mut self, address: &str) -> bool {
        let address = normalize(address);
        if address.is_empty() || self.senders.contains(&address) {
            return false;
        }
        self.senders.push(address);
        self.senders.sort();
        true
    }

    /// Gibt die Domain einer Adresse frei; `false`, wenn sie schon freigegeben war.
    pub fn add_domain_of(&mut self, address: &str) -> bool {
        let Some(domain) = domain_of(&normalize(address)) else {
            return false;
        };
        if self.domains.contains(&domain) {
            return false;
        }
        self.domains.push(domain);
        self.domains.sort();
        true
    }

    /// Entfernt eine Freigabe (Adresse oder Domain).
    pub fn remove(&mut self, entry: &str) {
        let entry = normalize(entry);
        self.senders.retain(|s| *s != entry);
        self.domains.retain(|d| *d != entry);
    }
}

/// Was über eine Mail bekannt ist.
#[derive(Debug, Clone, Copy, Default)]
pub struct Situation<'a> {
    /// Absenderadresse.
    pub sender: Option<&'a str>,
    /// Liegt in einem Ordner mit der Rolle Spam.
    pub spam: bool,
    /// Man hat selbst schon an diesen Absender geschrieben (Gesendet).
    pub wrote_to_sender: bool,
}

/// Werden externe Inhalte dieser Mail ohne Klick geladen?
pub fn loads_automatically(
    rule: ExternalContent,
    approved: &Approved,
    situation: Situation<'_>,
) -> bool {
    if situation.spam {
        return false;
    }
    let listed = situation.sender.is_some_and(|s| approved.allows(s));
    match rule {
        ExternalContent::Never => listed,
        ExternalContent::TrustedSenders => listed || situation.wrote_to_sender,
        ExternalContent::Always => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(sender: &str) -> Situation<'_> {
        Situation {
            sender: Some(sender),
            ..Situation::default()
        }
    }

    #[test]
    fn never_loads_only_for_approved_senders() {
        let mut approved = Approved::default();
        let rule = ExternalContent::Never;
        assert!(!loads_automatically(
            rule,
            &approved,
            at("news@shop.example")
        ));
        assert!(approved.add_sender("News@Shop.Example"));
        assert!(!approved.add_sender("news@shop.example"), "doppelt");
        assert!(loads_automatically(
            rule,
            &approved,
            at("news@shop.example")
        ));
        assert!(loads_automatically(
            rule,
            &approved,
            at("<NEWS@shop.example>")
        ));
        assert!(!loads_automatically(
            rule,
            &approved,
            at("info@shop.example")
        ));
        assert!(!loads_automatically(
            rule,
            &approved,
            Situation {
                wrote_to_sender: true,
                ..at("anna@example.org")
            }
        ));
    }

    #[test]
    fn domains_cover_all_addresses_and_subdomains() {
        let mut approved = Approved::default();
        assert!(approved.add_domain_of("news@Shop.Example"));
        assert_eq!(approved.domains, vec!["shop.example".to_owned()]);
        assert!(approved.allows("info@shop.example"));
        assert!(approved.allows("info@mail.shop.example"));
        assert!(!approved.allows("info@badshop.example"));
        assert!(!approved.allows("ohne-domain"));
        approved.remove("shop.example");
        assert!(!approved.allows("info@shop.example"));
    }

    #[test]
    fn trusted_senders_include_correspondents() {
        let approved = Approved::default();
        let rule = ExternalContent::TrustedSenders;
        assert!(!loads_automatically(
            rule,
            &approved,
            at("anna@example.org")
        ));
        assert!(loads_automatically(
            rule,
            &approved,
            Situation {
                wrote_to_sender: true,
                ..at("anna@example.org")
            }
        ));
    }

    #[test]
    fn always_except_spam() {
        let mut approved = Approved::default();
        approved.add_sender("news@shop.example");
        assert!(loads_automatically(
            ExternalContent::Always,
            &approved,
            at("x@y.example")
        ));
        for rule in [
            ExternalContent::Never,
            ExternalContent::TrustedSenders,
            ExternalContent::Always,
        ] {
            assert!(!loads_automatically(
                rule,
                &approved,
                Situation {
                    spam: true,
                    wrote_to_sender: true,
                    ..at("news@shop.example")
                }
            ));
        }
    }

    #[test]
    fn account_rule_overrides_global() {
        assert_eq!(
            ImageRule::Global.resolve(ExternalContent::Always),
            ExternalContent::Always
        );
        assert_eq!(
            ImageRule::Never.resolve(ExternalContent::Always),
            ExternalContent::Never
        );
        assert_eq!(
            ImageRule::TrustedSenders.resolve(ExternalContent::Never),
            ExternalContent::TrustedSenders
        );
    }

    #[test]
    fn domain_parsing() {
        assert_eq!(domain_of("a@B.de").as_deref(), Some("b.de"));
        assert_eq!(domain_of("\"x@y\"@z.de").as_deref(), Some("z.de"));
        assert_eq!(domain_of("kein"), None);
        assert_eq!(domain_of("a@"), None);
    }
}
