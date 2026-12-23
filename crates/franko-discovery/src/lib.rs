//! Server-Einstellungen aus der Mailadresse finden (M13, Konzept „Autodiscovery“).
//!
//! Reihenfolge, jede Quelle mit Zeitlimit (im [`Net`]-Zugang):
//! 1. Autoconfig des Anbieters (`autoconfig.<domain>`, dann `/.well-known/autoconfig/`, erst
//!    HTTPS, zuletzt HTTP – per HTTP geladen gilt als unsicher),
//! 2. Thunderbird-ISPDB,
//! 3. MX auflösen und den Hoster in der ISPDB nachschlagen,
//! 4. DNS-SRV nach RFC 6186,
//! 5. Raten (`imap.`, `mail.`, `smtp.`) mit Test-Verbindung.
//!
//! Das Ergebnis ist ein Vorschlag; der Assistent zeigt ihn immer an und lässt ihn ändern.

pub mod autoconfig;
pub mod keys;
pub mod net;
pub mod oauth;
pub mod publish;
pub mod srv;
pub mod tokens;

use std::future::Future;

pub use autoconfig::{Auth, Server};
use franko_core::account::Security;
use franko_core::i18n::{tr, trf};

/// Adresse der Thunderbird-ISPDB.
pub const ISPDB: &str = "https://autoconfig.thunderbird.net/v1.1/";

/// Woher ein Vorschlag stammt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Autoconfig des Anbieters; `secure` = per HTTPS geladen.
    Provider {
        secure: bool,
    },
    Ispdb,
    /// ISPDB-Eintrag des Mail-Hosters, gefunden über den MX-Eintrag.
    Mx {
        hoster: String,
    },
    Srv,
    /// Geraten und per Verbindung bestätigt.
    Guess,
}

impl Source {
    /// Ob der Vorschlag über einen ungesicherten Weg kam (dann besonders hervorheben).
    pub fn insecure(&self) -> bool {
        matches!(self, Source::Provider { secure: false })
    }

    /// Beschreibung für den Assistenten.
    pub fn label(&self) -> String {
        match self {
            Source::Provider { secure: true } => tr("Einstellungen des Anbieters").to_owned(),
            Source::Provider { secure: false } => {
                tr("Einstellungen des Anbieters (unverschlüsselt geladen)").to_owned()
            }
            Source::Ispdb => tr("Thunderbird-Datenbank").to_owned(),
            Source::Mx { hoster } => trf(
                "Thunderbird-Datenbank, Mail-Hoster {hoster}",
                &[("hoster", hoster)],
            ),
            Source::Srv => tr("DNS-Einträge der Domain").to_owned(),
            Source::Guess => tr("Übliche Servernamen, Verbindung getestet").to_owned(),
        }
    }
}

/// Ein Vorschlag für IMAP und SMTP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub source: Source,
    pub display_name: Option<String>,
    pub imap: Server,
    pub smtp: Option<Server>,
}

impl Proposal {
    /// Verbindet eine Seite unverschlüsselt? Dann nur nach ausdrücklicher Bestätigung übernehmen.
    pub fn unencrypted(&self) -> bool {
        self.imap.security == Security::None
            || self
                .smtp
                .as_ref()
                .is_some_and(|s| s.security == Security::None)
    }
}

/// Netzzugang der Suche. Jede Methode hält ihr eigenes Zeitlimit ein und liefert bei Fehlern
/// „nichts“ – eine Quelle, die nicht antwortet, hält die Suche nicht auf.
pub trait Net: Sync {
    /// HTTP(S)-GET, Inhalt als Text.
    fn get(&self, url: &str) -> impl Future<Output = Option<String>> + Send;
    /// SRV-Einträge eines Namens.
    fn srv(&self, name: &str) -> impl Future<Output = Vec<srv::Record>> + Send;
    /// MX-Ziele einer Domain, beste zuerst.
    fn mx(&self, domain: &str) -> impl Future<Output = Vec<String>> + Send;
    /// Nimmt der Server Verbindungen an?
    fn reachable(
        &self,
        host: &str,
        port: u16,
        security: Security,
    ) -> impl Future<Output = bool> + Send;
}

/// Domain der Adresse in Kleinbuchstaben; `None` ohne `@` oder mit leerer Domain.
pub fn domain_of(address: &str) -> Option<String> {
    let (_, domain) = address.trim().rsplit_once('@')?;
    let domain = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    (!domain.is_empty() && domain.contains('.') && !domain.contains(['/', ' ', '?', '#', ':']))
        .then_some(domain)
}

/// Basis-Domain eines Hosts für die ISPDB (`mx00.emig.gmx.net` → `gmx.net`,
/// `mail.example.co.uk` → `example.co.uk`).
pub fn base_domain(host: &str) -> String {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let labels: Vec<&str> = host.split('.').collect();
    // Zweistufige Endungen, die oft vorkommen (keine vollständige Public-Suffix-Liste).
    const SECOND_LEVEL: [&str; 8] = ["co", "com", "org", "net", "ac", "gov", "or", "ne"];
    let n = labels.len();
    let take = if n >= 3 && labels[n - 1].len() == 2 && SECOND_LEVEL.contains(&labels[n - 2]) {
        3
    } else {
        2
    };
    labels[n.saturating_sub(take)..].join(".")
}

/// Adressen der Anbieter-Autoconfig, sichere zuerst.
pub fn provider_urls(domain: &str, address: &str) -> Vec<(String, bool)> {
    let query = format!("?emailaddress={}", urlencode(address));
    vec![
        (
            format!("https://autoconfig.{domain}/mail/config-v1.1.xml{query}"),
            true,
        ),
        (
            format!("https://{domain}/.well-known/autoconfig/mail/config-v1.1.xml"),
            true,
        ),
        (
            format!("http://autoconfig.{domain}/mail/config-v1.1.xml{query}"),
            false,
        ),
    ]
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn from_config(config: autoconfig::Config, source: Source) -> Option<Proposal> {
    let imap = config.imap.into_iter().next()?;
    Some(Proposal {
        source,
        display_name: config.display_name,
        imap,
        smtp: config.smtp.into_iter().next(),
    })
}

/// Sucht Einstellungen für `address` und liefert den ersten Treffer der Reihenfolge oben.
pub async fn discover<N: Net>(net: &N, address: &str) -> Option<Proposal> {
    let domain = domain_of(address)?;

    // 1. Anbieter.
    for (url, secure) in provider_urls(&domain, address) {
        if let Some(xml) = net.get(&url).await
            && let Ok(config) = autoconfig::parse(&xml, address)
            && let Some(p) = from_config(config, Source::Provider { secure })
        {
            return Some(p);
        }
    }
    // 2. ISPDB.
    if let Some(p) = ispdb(net, &domain, address, Source::Ispdb).await {
        return Some(p);
    }
    // 3. MX → Hoster in der ISPDB.
    if let Some(mx) = net.mx(&domain).await.into_iter().next() {
        let hoster = base_domain(&mx);
        let source = Source::Mx {
            hoster: hoster.clone(),
        };
        if hoster != domain
            && let Some(p) = ispdb(net, &hoster, address, source).await
        {
            return Some(p);
        }
    }
    // 4. SRV.
    if let Some(imap) = srv_server(net, &domain, true, address).await {
        let smtp = srv_server(net, &domain, false, address).await;
        return Some(Proposal {
            source: Source::Srv,
            display_name: None,
            imap,
            smtp,
        });
    }
    // 5. Raten.
    guess(net, &domain, address).await
}

async fn ispdb<N: Net>(net: &N, domain: &str, address: &str, source: Source) -> Option<Proposal> {
    let xml = net.get(&format!("{ISPDB}{domain}")).await?;
    from_config(autoconfig::parse(&xml, address).ok()?, source)
}

async fn srv_server<N: Net>(net: &N, domain: &str, imap: bool, address: &str) -> Option<Server> {
    for (name, security) in srv::names(domain, imap) {
        if let Some((host, port)) = srv::best(&net.srv(&name).await) {
            return Some(Server {
                host,
                port,
                security,
                auth: Auth::Password,
                username: address.to_owned(),
            });
        }
    }
    None
}

/// Kandidaten beim Raten, beste zuerst.
pub fn guesses(domain: &str, imap: bool) -> Vec<(String, u16, Security)> {
    let (names, tls, starttls) = if imap {
        (["imap", "mail"], 993, 143)
    } else {
        (["smtp", "mail"], 465, 587)
    };
    let mut out = Vec::new();
    for name in names {
        out.push((format!("{name}.{domain}"), tls, Security::Tls));
    }
    for name in names {
        out.push((format!("{name}.{domain}"), starttls, Security::StartTls));
    }
    out
}

async fn guess<N: Net>(net: &N, domain: &str, address: &str) -> Option<Proposal> {
    let mut found = [None, None];
    for (slot, imap) in [(0, true), (1, false)] {
        for (host, port, security) in guesses(domain, imap) {
            if net.reachable(&host, port, security).await {
                found[slot] = Some(Server {
                    host,
                    port,
                    security,
                    auth: Auth::Password,
                    username: address.to_owned(),
                });
                break;
            }
        }
    }
    let [imap, smtp] = found;
    Some(Proposal {
        source: Source::Guess,
        display_name: None,
        imap: imap?,
        smtp,
    })
}

#[cfg(test)]
mod tests;
