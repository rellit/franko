//! Echter Netzzugang der Suche: HTTPS über den Client aus `franko-net` (keine Cookies, kein
//! Referer, Größenlimit), DNS über `hickory-resolver` mit der Konfiguration des Systems,
//! Test-Verbindungen über `franko-net`.

use std::net::SocketAddr;
use std::time::Duration;

use franko_core::account::Security;
use franko_net::http::Fetcher;
use franko_net::{NetError, Stream, Timeouts, Trust};
use hickory_resolver::TokioResolver;
use hickory_resolver::config::{NameServerConfig, ResolverConfig};
use hickory_resolver::net::runtime::TokioRuntimeProvider;
use hickory_resolver::proto::rr::RData;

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
