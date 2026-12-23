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

impl crate::publish::PublishNet for SystemKeyNet {
    async fn post_json(&self, url: &str, body: String) -> Option<(u16, Vec<u8>)> {
        self.http.as_ref()?.post_json(url, body).await.ok()
    }

    async fn post_form(&self, url: &str, body: String) -> Option<(u16, Vec<u8>)> {
        self.http.as_ref()?.post_form(url, body).await.ok()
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

    /// Hochladen gegen einen lokalen Server (Mock): keys.openpgp.org mit `upload` und
    /// `request-verify`, Mailvelope, HKP; Web Key Service finden. Ohne Cookies und Referrer.
    #[tokio::test]
    async fn publishing_against_a_local_server() {
        use crate::publish::{self, VksStatus};
        let server = franko_net::testing::HttpServer::start().await;
        let key = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/crypto/pgp-ed.pub.asc"),
        )
        .unwrap();
        server.put(
            "/vks/vks/v1/upload",
            br#"{"key_fpr":"AB","status":{"Ed@example.org":"unpublished"},"token":"t0k"}"#.to_vec(),
        );
        server.put(
            "/vks/vks/v1/request-verify",
            br#"{"key_fpr":"AB","status":{"ed@example.org":"pending"},"token":"t0k"}"#.to_vec(),
        );
        server.put("/mv/api/v1/key", Vec::new());
        server.put("/hkp/pks/add", Vec::new());
        let endpoints = crate::keys::Endpoints::local(&server.url(""));
        let net = SystemKeyNet::with_name_server("127.0.0.1:9".parse().unwrap());

        let up = publish::vks_upload(&net, &endpoints, &key).await.unwrap();
        assert_eq!(up.token, "t0k");
        assert_eq!(
            up.status,
            [("ed@example.org".into(), VksStatus::Unpublished)]
        );
        let verify = publish::vks_request_verify(
            &net,
            &endpoints,
            &up.token,
            &["ed@example.org".into()],
            "de_DE",
        )
        .await
        .unwrap();
        assert_eq!(
            verify.status,
            [("ed@example.org".into(), VksStatus::Pending)]
        );
        publish::mailvelope_upload(&net, &endpoints, &key, &["ed@example.org".into()])
            .await
            .unwrap();
        publish::hkp_upload(&net, &endpoints, &key).await.unwrap();

        let requests = server.requests();
        let by_path = |p: &str| requests.iter().find(|r| r.path == p).unwrap().clone();
        let upload = by_path("/vks/vks/v1/upload");
        assert_eq!(upload.method, "POST");
        let json: serde_json::Value = serde_json::from_slice(&upload.body).unwrap();
        assert_eq!(json["keytext"].as_str().unwrap(), key);
        let verify = by_path("/vks/vks/v1/request-verify");
        let json: serde_json::Value = serde_json::from_slice(&verify.body).unwrap();
        assert_eq!(json["token"], "t0k");
        assert_eq!(json["addresses"][0], "ed@example.org");
        assert_eq!(json["locale"][0], "de_DE");
        let mv = by_path("/mv/api/v1/key");
        let json: serde_json::Value = serde_json::from_slice(&mv.body).unwrap();
        assert_eq!(json["publicKeyArmored"].as_str().unwrap(), key);
        assert_eq!(json["emails"][0], "ed@example.org");
        let hkp = by_path("/hkp/pks/add");
        assert!(
            hkp.head
                .to_ascii_lowercase()
                .contains("application/x-www-form-urlencoded")
        );
        assert!(String::from_utf8_lossy(&hkp.body).starts_with("keytext=-----BEGIN%20PGP"));
        for r in &requests {
            let head = r.head.to_ascii_lowercase();
            assert!(!head.contains("\r\ncookie:"), "{head}");
            assert!(!head.contains("\r\nreferer:"), "{head}");
        }

        // Unerwartete Antwort; nicht erreichbar.
        server.put("/vks/vks/v1/upload", Vec::new());
        let dead = crate::keys::Endpoints::local("http://127.0.0.1:9");
        assert_eq!(
            publish::hkp_upload(&net, &dead, &key).await.unwrap_err(),
            publish::PublishError::Unreachable
        );
        assert_eq!(
            publish::vks_upload(&net, &endpoints, &key)
                .await
                .unwrap_err(),
            publish::PublishError::Invalid
        );

        // Web Key Service: Submission-Adresse (erweiterte Methode fehlt, direkte da) und deren
        // Schlüssel im WKD.
        assert!(
            publish::wks_service(&net, &endpoints, "ed@example.org")
                .await
                .is_none()
        );
        server.put(
            "/example.org/.well-known/openpgpkey/submission-address",
            b"ed@example.org\n".to_vec(),
        );
        let hash = franko_crypto::wkd_hash("ed");
        server.put(
            &format!("/example.org/.well-known/openpgpkey/hu/{hash}?l=ed"),
            key.clone().into_bytes(),
        );
        let wks = publish::wks_service(&net, &endpoints, "Ed@Example.org")
            .await
            .unwrap();
        assert_eq!(wks.submission, "ed@example.org");
        assert_eq!(wks.key, key.as_bytes());
    }

    /// **WKD-Dateien exportieren**: so auf einen Webserver gelegt, findet Frankos WKD-Suche den
    /// Schlüssel – mit der erweiterten und mit der direkten Methode.
    #[tokio::test]
    async fn exported_wkd_files_are_found() {
        use franko_core::settings::KeyDirectory;
        let dir = std::env::temp_dir().join(format!("franko-wkd-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut store =
            franko_crypto::KeyStore::open_with(&dir, franko_crypto::KdfStrength::Weak).unwrap();
        let info = store
            .generate_openpgp(
                "Anna",
                "anna@example.org",
                &franko_core::secret::Secret::new("x"),
            )
            .unwrap();
        let files = store.wkd_files(&info.key).unwrap();
        let net = SystemKeyNet::with_name_server("127.0.0.1:9".parse().unwrap());
        for advanced in [true, false] {
            let server = franko_net::testing::HttpServer::start().await;
            for f in &files {
                if f.path.starts_with("openpgpkey.") == advanced && f.path.contains("/hu/") {
                    server.put(&format!("/{}?l=anna", f.path), f.data.clone());
                }
            }
            let endpoints = crate::keys::Endpoints::local(&server.url(""));
            let hit =
                crate::keys::by_address(&net, &endpoints, "anna@example.org", &[KeyDirectory::Wkd])
                    .await
                    .unwrap_or_else(|| panic!("advanced={advanced}: {:?}", server.requests()));
            assert!(franko_crypto::has_fingerprint(
                &hit.data,
                &info.key.fingerprint
            ));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
