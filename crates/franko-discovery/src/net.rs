//! Echter Netzzugang der Suche: HTTPS über den Client aus `franko-net` (keine Cookies, kein
//! Referer, Größenlimit), DNS über `hickory-resolver` mit der Konfiguration des Systems,
//! Test-Verbindungen über `franko-net`. Die Schlüsselsuche ([`SystemKeyNet`]) hat einen eigenen
//! Resolver, der DNSSEC prüft.

use std::net::SocketAddr;
use std::time::Duration;

use franko_core::account::Security;
use franko_net::http::Fetcher;
use franko_net::{NetError, Stream, Timeouts, Trust};
use hickory_resolver::TokioResolver;
use hickory_resolver::config::{NameServerConfig, ResolverConfig};
use hickory_resolver::net::runtime::TokioRuntimeProvider;
use hickory_resolver::proto::dnssec::Proof;
use hickory_resolver::proto::rr::{RData, Record, RecordType};

use crate::keys::{DnsKey, KeyNet};
use crate::{Net, srv};

/// Zeitlimit je Quelle.
pub const TIMEOUT: Duration = Duration::from_secs(6);
/// Größte Autoconfig-Datei.
pub const MAX_BYTES: usize = 256 * 1024;

pub struct SystemNet {
    http: Option<Fetcher>,
    dns: Option<TokioResolver>,
}

impl SystemNet {
    /// DNS mit der Konfiguration des Systems.
    pub fn new() -> Self {
        let dns = TokioResolver::builder_tokio()
            .map(|mut b| {
                b.options_mut().timeout = TIMEOUT / 2;
                b.options_mut().attempts = 1;
                b
            })
            .and_then(|b| b.build())
            .inspect_err(|e| tracing::warn!("Autodiscovery ohne DNS: {e}"))
            .ok();
        Self { http: http(), dns }
    }

    /// DNS über genau diesen Server (UDP), ohne die Konfiguration des Systems – für Tests mit
    /// einem lokalen DNS-Server und für Netze mit eigenem Resolver.
    pub fn with_name_server(server: SocketAddr) -> Self {
        let mut ns = NameServerConfig::udp(server.ip());
        for c in &mut ns.connections {
            c.port = server.port();
        }
        let mut builder = TokioResolver::builder_with_config(
            ResolverConfig::from_name_servers(vec![ns]),
            TokioRuntimeProvider::default(),
        );
        builder.options_mut().timeout = TIMEOUT / 2;
        builder.options_mut().attempts = 1;
        let dns = builder
            .build()
            .inspect_err(|e| tracing::warn!("Autodiscovery ohne DNS: {e}"))
            .ok();
        Self { http: http(), dns }
    }
}

fn http() -> Option<Fetcher> {
    Fetcher::with_limit(TIMEOUT, MAX_BYTES)
        .inspect_err(|e| tracing::warn!("Autodiscovery ohne HTTP: {e}"))
        .ok()
}

impl Default for SystemNet {
    fn default() -> Self {
        Self::new()
    }
}

impl Net for SystemNet {
    async fn get(&self, url: &str) -> Option<String> {
        let body = self.http.as_ref()?.get(url).await.ok()?;
        String::from_utf8(body).ok()
    }

    async fn srv(&self, name: &str) -> Vec<srv::Record> {
        let Some(dns) = &self.dns else {
            return Vec::new();
        };
        let Ok(Ok(lookup)) =
            tokio::time::timeout(TIMEOUT, dns.srv_lookup(format!("{name}."))).await
        else {
            return Vec::new();
        };
        lookup
            .answers()
            .iter()
            .filter_map(|r| match &r.data {
                RData::SRV(s) => Some(srv::Record {
                    priority: s.priority,
                    weight: s.weight,
                    port: s.port,
                    target: s.target.to_ascii(),
                }),
                _ => None,
            })
            .collect()
    }

    async fn mx(&self, domain: &str) -> Vec<String> {
        let Some(dns) = &self.dns else {
            return Vec::new();
        };
        let Ok(Ok(lookup)) =
            tokio::time::timeout(TIMEOUT, dns.mx_lookup(format!("{domain}."))).await
        else {
            return Vec::new();
        };
        let mut found: Vec<(u16, String)> = lookup
            .answers()
            .iter()
            .filter_map(|r| match &r.data {
                RData::MX(m) => Some((m.preference, m.exchange.to_ascii())),
                _ => None,
            })
            .collect();
        found.sort();
        found
            .into_iter()
            .map(|(_, h)| h.trim_end_matches('.').to_owned())
            .filter(|h| !h.is_empty())
            .collect()
    }

    async fn reachable(&self, host: &str, port: u16, security: Security) -> bool {
        let timeouts = Timeouts {
            connect: TIMEOUT / 2,
            tls: TIMEOUT / 2,
            response: TIMEOUT / 2,
        };
        match security {
            Security::Tls => matches!(
                Stream::connect_tls(host, port, &Trust::default(), timeouts).await,
                // Ein Server mit unbekanntem Zertifikat ist trotzdem da; den Rest klärt
                // „Verbindung testen“ mit dem Zertifikatsdialog.
                Ok(_) | Err(NetError::Untrusted(_))
            ),
            Security::StartTls | Security::None => {
                Stream::connect_plain(host, port, timeouts).await.is_ok()
            }
        }
    }
}

/// Zeitlimit je Abruf der Schlüsselsuche.
pub const KEY_TIMEOUT: Duration = Duration::from_secs(10);

/// Netzzugang der Schlüsselsuche (ADR 0023): HTTPS wie bei der Autodiscovery, Antworten bis
/// [`franko_crypto::MAX_KEY_SIZE`]; DNS mit DNSSEC-Prüfung gegen die Wurzelschlüssel, die
/// `hickory` mitbringt.
pub struct SystemKeyNet {
    http: Option<Fetcher>,
    dns: Option<TokioResolver>,
}

impl SystemKeyNet {
    /// DNS mit der Konfiguration des Systems.
    pub fn new() -> Self {
        let dns = TokioResolver::builder_tokio()
            .map(|mut b| {
                key_dns_options(b.options_mut());
                b
            })
            .and_then(|b| b.build())
            .inspect_err(|e| tracing::warn!("Schlüsselsuche ohne DNS: {e}"))
            .ok();
        Self {
            http: key_http(),
            dns,
        }
    }

    /// DNS über genau diesen Server (Tests): kurzer Zeitablauf, ein toter Server bremst nicht.
    pub fn with_name_server(server: SocketAddr) -> Self {
        let mut ns = NameServerConfig::udp(server.ip());
        for c in &mut ns.connections {
            c.port = server.port();
        }
        let mut builder = TokioResolver::builder_with_config(
            ResolverConfig::from_name_servers(vec![ns]),
            TokioRuntimeProvider::default(),
        );
        key_dns_options(builder.options_mut());
        builder.options_mut().timeout = Duration::from_millis(300);
        let dns = builder
            .build()
            .inspect_err(|e| tracing::warn!("Schlüsselsuche ohne DNS: {e}"))
            .ok();
        Self {
            http: key_http(),
            dns,
        }
    }
}

impl Default for SystemKeyNet {
    fn default() -> Self {
        Self::new()
    }
}

fn key_dns_options(o: &mut hickory_resolver::config::ResolverOpts) {
    o.timeout = KEY_TIMEOUT / 2;
    o.attempts = 1;
    o.validate = true;
}

fn key_http() -> Option<Fetcher> {
    Fetcher::with_limit(KEY_TIMEOUT, franko_crypto::MAX_KEY_SIZE)
        .inspect_err(|e| tracing::warn!("Schlüsselsuche ohne HTTP: {e}"))
        .ok()
}

/// `OPENPGPKEY`-Einträge einer Antwort; `secure` nur mit geprüfter DNSSEC-Kette.
pub(crate) fn dane_keys(records: &[Record]) -> Vec<DnsKey> {
    records
        .iter()
        .filter_map(|r| match &r.data {
            RData::OPENPGPKEY(k) => Some(DnsKey {
                data: k.public_key.clone(),
                secure: r.proof == Proof::Secure,
            }),
            _ => None,
        })
        .collect()
}

impl KeyNet for SystemKeyNet {
    async fn fetch(&self, url: &str) -> Option<Vec<u8>> {
        self.http.as_ref()?.get(url).await.ok()
    }

    async fn openpgpkey(&self, name: &str) -> Vec<DnsKey> {
        let Some(dns) = &self.dns else {
            return Vec::new();
        };
        match tokio::time::timeout(KEY_TIMEOUT, dns.lookup(name, RecordType::OPENPGPKEY)).await {
            Ok(Ok(lookup)) => dane_keys(lookup.answers()),
            // Ungültige Signaturen meldet der Resolver als Fehler: kein Treffer.
            Ok(Err(e)) => {
                tracing::debug!("DANE: {e}");
                Vec::new()
            }
            Err(_) => Vec::new(),
        }
    }
}

#[cfg(test)]
mod key_tests {
    use super::*;
    use hickory_resolver::proto::rr::Name;
    use hickory_resolver::proto::rr::rdata::{A, OPENPGPKEY};

    fn record(data: RData, proof: Proof) -> Record {
        let mut r = Record::from_rdata(
            Name::from_ascii("x._openpgpkey.example.org.").unwrap(),
            300,
            data,
        );
        r.proof = proof;
        r
    }

    #[test]
    fn only_records_with_a_verified_chain_count_as_secure() {
        let key = |b: &[u8]| RData::OPENPGPKEY(OPENPGPKEY::new(b.to_vec()));
        let answers = [
            record(key(b"sicher"), Proof::Secure),
            record(key(b"unsigniert"), Proof::Insecure),
            record(key(b"gefaelscht"), Proof::Bogus),
            record(key(b"unklar"), Proof::Indeterminate),
            record(RData::A(A::new(192, 0, 2, 1)), Proof::Secure),
        ];
        let keys = dane_keys(&answers);
        let secure: Vec<&[u8]> = keys
            .iter()
            .filter(|k| k.secure)
            .map(|k| k.data.as_slice())
            .collect();
        assert_eq!(secure, [b"sicher".as_slice()]);
        assert_eq!(keys.len(), 4, "andere Einträge fallen weg");
    }

    /// Echte Abrufe gegen einen lokalen Server: ohne Cookies, Referrer und User-Agent; WKD
    /// erweitert vor direkt, dann keys.openpgp.org.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn lookups_against_a_local_server_carry_no_cookies_or_referrer() {
        let server = franko_net::testing::HttpServer::start().await;
        let key = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/crypto/pgp-ed.pub.asc"),
        )
        .unwrap();
        server.put("/vks/vks/v1/by-email/ed%40example.org", key.clone());
        let endpoints = crate::keys::Endpoints::local(&server.url(""));
        let net = SystemKeyNet::with_name_server("127.0.0.1:9".parse().unwrap());
        let dirs = [
            franko_core::settings::KeyDirectory::Wkd,
            franko_core::settings::KeyDirectory::KeysOpenpgpOrg,
        ];
        let hit = crate::keys::by_address(&net, &endpoints, "ed@example.org", &dirs)
            .await
            .unwrap();
        assert_eq!(
            hit.directory,
            franko_core::settings::KeyDirectory::KeysOpenpgpOrg
        );
        assert_eq!(hit.data, key);
        let requests = server.requests();
        let paths: Vec<&str> = requests.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths.len(), 3, "{paths:?}");
        assert!(
            paths[0].starts_with("/openpgpkey.example.org/.well-known/openpgpkey/example.org/hu/")
        );
        assert!(paths[1].starts_with("/example.org/.well-known/openpgpkey/hu/"));
        for r in &requests {
            let head = r.head.to_ascii_lowercase();
            assert!(!head.contains("\r\ncookie:"), "{head}");
            assert!(!head.contains("\r\nreferer:"), "{head}");
            assert!(!head.contains("\r\nuser-agent:"), "{head}");
        }
    }

    /// Alle Verzeichnisse an: WKD erweitert → direkt → (DANE per DNS) → keys.openpgp.org →
    /// Mailvelope, nichts nach dem Treffer; der HKP-Server wird nach Adresse nie gefragt.
    #[tokio::test]
    async fn all_directories_in_order_until_mailvelope_hits() {
        use franko_core::settings::KeyDirectory;
        let server = franko_net::testing::HttpServer::start().await;
        let key = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/crypto/pgp-ed.pub.asc"),
        )
        .unwrap();
        let json =
            serde_json::json!({ "publicKeyArmored": String::from_utf8(key.clone()).unwrap() });
        server.put(
            "/mv/api/v1/key?email=ed%40example.org",
            json.to_string().into_bytes(),
        );
        let endpoints = crate::keys::Endpoints::local(&server.url(""));
        let net = SystemKeyNet::with_name_server("127.0.0.1:9".parse().unwrap());
        let hit = crate::keys::by_address(&net, &endpoints, "ed@example.org", &KeyDirectory::ALL)
            .await
            .unwrap();
        assert_eq!(hit.directory, KeyDirectory::Mailvelope);
        assert_eq!(hit.data, key);
        let paths: Vec<String> = server.requests().into_iter().map(|r| r.path).collect();
        assert_eq!(paths.len(), 4, "{paths:?}");
        assert!(paths[0].starts_with("/openpgpkey.example.org/"));
        assert!(paths[1].starts_with("/example.org/"));
        assert!(paths[2].starts_with("/vks/vks/v1/by-email/"));
        assert!(paths[3].starts_with("/mv/api/v1/key?email="));
    }
}
