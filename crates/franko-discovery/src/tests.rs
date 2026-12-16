//! Reihenfolge der Quellen mit einem Netz aus Tabellen.

use std::collections::HashMap;
use std::sync::Mutex;

use super::*;

#[derive(Default)]
struct FakeNet {
    pages: HashMap<String, String>,
    srv: HashMap<String, Vec<srv::Record>>,
    mx: HashMap<String, Vec<String>>,
    open: Vec<(String, u16)>,
    asked: Mutex<Vec<String>>,
}

impl Net for FakeNet {
    async fn get(&self, url: &str) -> Option<String> {
        self.asked.lock().unwrap().push(url.to_owned());
        self.pages.get(url).cloned()
    }
    async fn srv(&self, name: &str) -> Vec<srv::Record> {
        self.srv.get(name).cloned().unwrap_or_default()
    }
    async fn mx(&self, domain: &str) -> Vec<String> {
        self.mx.get(domain).cloned().unwrap_or_default()
    }
    async fn reachable(&self, host: &str, port: u16, _security: Security) -> bool {
        self.open.iter().any(|(h, p)| h == host && *p == port)
    }
}

fn config(host: &str, socket: &str, port: u16) -> String {
    format!(
        r#"<clientConfig><emailProvider id="x"><displayName>X</displayName>
        <incomingServer type="imap"><hostname>{host}</hostname><port>{port}</port>
        <socketType>{socket}</socketType><username>%EMAILADDRESS%</username></incomingServer>
        <outgoingServer type="smtp"><hostname>smtp.{host}</hostname><port>465</port>
        <socketType>SSL</socketType></outgoingServer></emailProvider></clientConfig>"#
    )
}

fn run<N: Net>(net: &N, address: &str) -> Option<Proposal> {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(discover(net, address))
}

#[test]
fn provider_first_https_before_http() {
    let mut net = FakeNet::default();
    net.pages.insert(
        "http://autoconfig.example.org/mail/config-v1.1.xml?emailaddress=anna%40example.org".into(),
        config("insecure.example.org", "SSL", 993),
    );
    net.pages.insert(
        "https://example.org/.well-known/autoconfig/mail/config-v1.1.xml".into(),
        config("imap.example.org", "SSL", 993),
    );
    net.pages.insert(
        format!("{ISPDB}example.org"),
        config("ispdb.example", "SSL", 993),
    );
    let p = run(&net, "anna@example.org").unwrap();
    assert_eq!(p.source, Source::Provider { secure: true });
    assert_eq!(p.imap.host, "imap.example.org");
    assert_eq!(p.smtp.unwrap().host, "smtp.imap.example.org");
    assert!(!p.source.insecure());
}

#[test]
fn http_config_is_marked_insecure() {
    let mut net = FakeNet::default();
    net.pages.insert(
        "http://autoconfig.example.org/mail/config-v1.1.xml?emailaddress=anna%40example.org".into(),
        config("mail.example.org", "STARTTLS", 143),
    );
    let p = run(&net, "anna@example.org").unwrap();
    assert!(p.source.insecure());
}

#[test]
fn ispdb_then_mx_hoster() {
    let mut net = FakeNet::default();
    net.mx
        .insert("my-domain.de".into(), vec!["mx00.emig.gmx.net".into()]);
    net.pages.insert(
        format!("{ISPDB}gmx.net"),
        config("imap.gmx.net", "SSL", 993),
    );
    let p = run(&net, "tim@my-domain.de").unwrap();
    assert_eq!(
        p.source,
        Source::Mx {
            hoster: "gmx.net".into()
        }
    );
    assert_eq!(p.imap.host, "imap.gmx.net");
    assert_eq!(p.imap.username, "tim@my-domain.de");
    let asked = net.asked.lock().unwrap();
    assert!(
        asked.contains(&format!("{ISPDB}my-domain.de")),
        "ISPDB vor MX"
    );
}

#[test]
fn srv_records() {
    let mut net = FakeNet::default();
    net.srv.insert(
        "_imap._tcp.example.net".into(),
        vec![srv::Record {
            priority: 0,
            weight: 0,
            port: 143,
            target: "imap.example.net.".into(),
        }],
    );
    net.srv.insert(
        "_submissions._tcp.example.net".into(),
        vec![srv::Record {
            priority: 0,
            weight: 0,
            port: 465,
            target: "smtp.example.net.".into(),
        }],
    );
    let p = run(&net, "a@example.net").unwrap();
    assert_eq!(p.source, Source::Srv);
    assert_eq!(
        (p.imap.host.as_str(), p.imap.port, p.imap.security),
        ("imap.example.net", 143, Security::StartTls)
    );
    let smtp = p.smtp.unwrap();
    assert_eq!((smtp.port, smtp.security), (465, Security::Tls));
}

#[test]
fn guessing_needs_a_reachable_imap_server() {
    let mut net = FakeNet::default();
    assert_eq!(run(&net, "a@nowhere.example"), None);
    net.open = vec![
        ("mail.nowhere.example".into(), 993),
        ("mail.nowhere.example".into(), 587),
    ];
    let p = run(&net, "a@nowhere.example").unwrap();
    assert_eq!(p.source, Source::Guess);
    assert_eq!(
        (p.imap.host.as_str(), p.imap.port),
        ("mail.nowhere.example", 993)
    );
    let smtp = p.smtp.unwrap();
    assert_eq!((smtp.port, smtp.security), (587, Security::StartTls));
}

#[test]
fn unencrypted_proposals_are_flagged() {
    let mut net = FakeNet::default();
    net.pages.insert(
        format!("{ISPDB}old.example"),
        config("old.example", "plain", 143),
    );
    let p = run(&net, "a@old.example").unwrap();
    assert!(p.unencrypted());
}

#[test]
fn helpers() {
    assert_eq!(
        domain_of(" Anna@Example.ORG ").as_deref(),
        Some("example.org")
    );
    assert_eq!(domain_of("anna"), None);
    assert_eq!(domain_of("anna@localhost"), None);
    assert_eq!(base_domain("mx00.emig.gmx.net."), "gmx.net");
    assert_eq!(base_domain("mail.example.co.uk"), "example.co.uk");
    assert_eq!(base_domain("example.org"), "example.org");
    assert_eq!(urlencode("a+b@c.de"), "a%2Bb%40c.de");
}
