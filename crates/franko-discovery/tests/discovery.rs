//! Integrationstest der Suche (M13): echte HTTP-Abrufe und echte DNS-Anfragen, beide gegen
//! Server auf `127.0.0.1`.
//!
//! Echt: der HTTP-Client aus `franko-net` (Limits, Statuscodes), `hickory-resolver` mit
//! UDP-Anfragen an einen DNS-Server, das Parsen der Autoconfig-Dateien und die Reihenfolge der
//! Quellen. Nachgebildet: die Adressierung – Abrufe von `https://autoconfig.<domain>/…` gehen
//! an den lokalen HTTP-Server (ohne TLS, die Quelle gilt trotzdem als „per HTTPS geladen“), und
//! der DNS-Server ist ein kleiner Responder in diesem Test, kein BIND/Unbound.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use franko_core::account::Security;
use franko_discovery::net::SystemNet;
use franko_discovery::{ISPDB, Net, Source, discover, provider_urls, srv};
use franko_net::testing::HttpServer;
use hickory_resolver::proto::op::{Message, ResponseCode};
use hickory_resolver::proto::rr::rdata::{MX, SRV};
use hickory_resolver::proto::rr::{Name, RData, Record};
use tokio::net::UdpSocket;

/// Netzzugang wie in der App, nur dass HTTP(S)-Adressen auf den lokalen Server zeigen.
struct Local {
    inner: SystemNet,
    http: HttpServer,
}

impl Local {
    /// Pfad auf dem lokalen Server für eine echte Adresse.
    fn path(url: &str) -> String {
        let (scheme, rest) = url.split_once("://").unwrap();
        format!("/{scheme}/{rest}")
    }

    /// Liefert unter der echten Adresse `url` künftig `body`.
    fn serve(&self, url: &str, body: &str) {
        self.http.put(&Self::path(url), body.as_bytes().to_vec());
    }
}

impl Net for Local {
    async fn get(&self, url: &str) -> Option<String> {
        self.inner.get(&self.http.url(&Self::path(url))).await
    }

    async fn srv(&self, name: &str) -> Vec<srv::Record> {
        self.inner.srv(name).await
    }

    async fn mx(&self, domain: &str) -> Vec<String> {
        self.inner.mx(domain).await
    }

    async fn reachable(&self, _host: &str, _port: u16, _security: Security) -> bool {
        // Raten würde echte Namen auflösen; die Tests enden vorher.
        false
    }
}

/// Kleiner autoritativer DNS-Server über UDP: beantwortet Anfragen aus `records`, sonst
/// NXDOMAIN. Zählt die Anfragen.
struct Dns {
    addr: SocketAddr,
    queries: Arc<Mutex<Vec<String>>>,
}

async fn dns_server(records: Vec<Record>) -> Dns {
    let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let addr = socket.local_addr().unwrap();
    let queries = Arc::new(Mutex::new(Vec::new()));
    let log = queries.clone();
    tokio::spawn(async move {
        let mut buf = [0u8; 4096];
        while let Ok((n, peer)) = socket.recv_from(&mut buf).await {
            let Ok(query) = Message::from_vec(&buf[..n]) else {
                continue;
            };
            let Some(q) = query.queries.first().cloned() else {
                continue;
            };
            log.lock()
                .unwrap()
                .push(format!("{} {}", q.query_type(), q.name()));
            let answers: Vec<Record> = records
                .iter()
                .filter(|r| &r.name == q.name() && r.record_type() == q.query_type())
                .cloned()
                .collect();
            let (id, op) = (query.metadata.id, query.metadata.op_code);
            let mut response = if answers.is_empty() {
                Message::error_msg(id, op, ResponseCode::NXDomain)
            } else {
                Message::response(id, op)
            };
            response.metadata.recursion_desired = query.metadata.recursion_desired;
            response.metadata.recursion_available = true;
            response.metadata.authoritative = true;
            response.add_query(q);
            response.add_answers(answers);
            let _ = socket.send_to(&response.to_vec().unwrap(), peer).await;
        }
    });
    Dns { addr, queries }
}

fn name(n: &str) -> Name {
    Name::from_ascii(n).unwrap()
}

fn srv_record(owner: &str, priority: u16, weight: u16, port: u16, target: &str) -> Record {
    Record::from_rdata(
        name(owner),
        300,
        RData::SRV(SRV::new(priority, weight, port, name(target))),
    )
}

fn mx_record(owner: &str, preference: u16, exchange: &str) -> Record {
    Record::from_rdata(
        name(owner),
        300,
        RData::MX(MX::new(preference, name(exchange))),
    )
}

async fn local(dns: &Dns) -> Local {
    Local {
        inner: SystemNet::with_name_server(dns.addr),
        http: HttpServer::start().await,
    }
}

const CONFIG: &str = r#"<?xml version="1.0"?>
<clientConfig version="1.1">
  <emailProvider id="example.test">
    <domain>example.test</domain>
    <displayName>Beispiel</displayName>
    <incomingServer type="imap">
      <hostname>imap.example.test</hostname><port>993</port><socketType>SSL</socketType>
      <authentication>password-cleartext</authentication><username>%EMAILADDRESS%</username>
    </incomingServer>
    <outgoingServer type="smtp">
      <hostname>smtp.example.test</hostname><port>587</port><socketType>STARTTLS</socketType>
      <authentication>password-cleartext</authentication><username>%EMAILLOCALPART%</username>
    </outgoingServer>
  </emailProvider>
</clientConfig>"#;

#[tokio::test]
async fn provider_autoconfig_over_http() {
    let dns = dns_server(Vec::new()).await;
    let net = local(&dns).await;
    let address = "tim@example.test";
    let urls = provider_urls("example.test", address);
    net.serve(&urls[0].0, CONFIG);

    let p = discover(&net, address).await.expect("Vorschlag");
    assert_eq!(p.source, Source::Provider { secure: true });
    assert!(!p.source.insecure() && !p.unencrypted());
    assert_eq!(p.display_name.as_deref(), Some("Beispiel"));
    assert_eq!(
        (p.imap.host.as_str(), p.imap.port, p.imap.security),
        ("imap.example.test", 993, Security::Tls)
    );
    let smtp = p.smtp.unwrap();
    assert_eq!(
        (
            smtp.host.as_str(),
            smtp.port,
            smtp.security,
            smtp.username.as_str()
        ),
        ("smtp.example.test", 587, Security::StartTls, "tim")
    );
    // Erster Treffer gewinnt: kein DNS nötig.
    assert!(dns.queries.lock().unwrap().is_empty());
    // Die Anfrage kam ohne Cookie, Referer oder Programmkennung an.
    let head = net.http.requests()[0].head.to_ascii_lowercase();
    assert!(!head.contains("cookie") && !head.contains("referer") && !head.contains("user-agent"));
}

#[tokio::test]
async fn plain_http_and_unencrypted_servers_are_flagged() {
    let dns = dns_server(Vec::new()).await;
    let net = local(&dns).await;
    let address = "tim@example.test";
    let urls = provider_urls("example.test", address);
    // Nur die unverschlüsselte Adresse antwortet, und die Datei schlägt Klartext vor.
    let plain = CONFIG
        .replace(
            "<port>993</port><socketType>SSL",
            "<port>143</port><socketType>plain",
        )
        .replace("STARTTLS", "plain");
    let (http_url, secure) = &urls[2];
    assert!(!secure);
    net.serve(http_url, &plain);

    let p = discover(&net, address).await.expect("Vorschlag");
    assert_eq!(p.source, Source::Provider { secure: false });
    assert!(p.source.insecure(), "per HTTP geladen");
    assert!(p.unencrypted(), "Klartext nur nach Bestätigung");
    assert_eq!(p.imap.security, Security::None);
    // Vorher wurden beide HTTPS-Adressen versucht.
    let paths: Vec<String> = net.http.requests().into_iter().map(|r| r.path).collect();
    assert_eq!(paths.len(), 3, "{paths:?}");
    assert!(paths[0].starts_with("/https/autoconfig.example.test/"));
    assert!(paths[1].starts_with("/https/example.test/.well-known/"));
}

#[tokio::test]
async fn mx_hoster_from_ispdb() {
    let dns = dns_server(vec![
        mx_record("kunde.test.", 20, "mx2.hoster.test."),
        mx_record("kunde.test.", 10, "mx1.eu.hoster.test."),
    ])
    .await;
    let net = local(&dns).await;
    net.serve(
        &format!("{ISPDB}hoster.test"),
        &CONFIG.replace("example.test", "hoster.test"),
    );
    let p = discover(&net, "anna@kunde.test").await.expect("Vorschlag");
    assert_eq!(
        p.source,
        Source::Mx {
            hoster: "hoster.test".into()
        }
    );
    assert_eq!(p.imap.host, "imap.hoster.test");
    assert!(
        dns.queries
            .lock()
            .unwrap()
            .iter()
            .any(|q| q.starts_with("MX kunde.test"))
    );
}

#[tokio::test]
async fn dns_srv_records_over_udp() {
    let dns = dns_server(vec![
        // Zwei IMAPS-Einträge: niedrigere Priorität gewinnt.
        srv_record(
            "_imaps._tcp.example.test.",
            10,
            0,
            993,
            "imap-b.example.test.",
        ),
        srv_record("_imaps._tcp.example.test.", 0, 5, 993, "imap.example.test."),
        srv_record("_imap._tcp.example.test.", 0, 1, 143, "imap.example.test."),
        // Kein SMTP mit TLS („.“: Dienst nicht angeboten), aber Submission mit STARTTLS.
        srv_record("_submissions._tcp.example.test.", 0, 0, 0, "."),
        srv_record(
            "_submission._tcp.example.test.",
            0,
            1,
            587,
            "smtp.example.test.",
        ),
    ])
    .await;
    let net = local(&dns).await;
    let p = discover(&net, "tim@example.test").await.expect("Vorschlag");
    assert_eq!(p.source, Source::Srv);
    assert_eq!(
        (p.imap.host.as_str(), p.imap.port, p.imap.security),
        ("imap.example.test", 993, Security::Tls)
    );
    assert!(!p.unencrypted());
    let smtp = p.smtp.expect("SMTP");
    assert_eq!(
        (smtp.host.as_str(), smtp.port, smtp.security),
        ("smtp.example.test", 587, Security::StartTls)
    );
    // Vorher: Anbieter (3×), ISPDB (1×) per HTTP und MX per DNS – alle ohne Treffer.
    assert_eq!(net.http.count(), 4);
    let queries = dns.queries.lock().unwrap().clone();
    assert!(
        queries.contains(&"MX example.test.".to_string()),
        "{queries:?}"
    );
    assert!(
        queries.contains(&"SRV _submission._tcp.example.test.".to_string()),
        "{queries:?}"
    );
}

#[tokio::test]
async fn nothing_found_is_none() {
    let dns = dns_server(Vec::new()).await;
    let net = local(&dns).await;
    assert_eq!(discover(&net, "tim@nirgends.test").await, None);
}
