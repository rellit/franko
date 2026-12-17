//! Mozilla-Autoconfig-XML (`config-v1.1.xml`) lesen: vom Anbieter (`autoconfig.<domain>`,
//! `/.well-known/autoconfig/`) und aus der Thunderbird-ISPDB.
//!
//! Fehlertolerant: unbekannte Elemente, fehlende Ports oder unbekannte Verfahren lassen einen
//! Server aus, nicht die ganze Datei. Nur IMAP und SMTP zählen (kein POP3, kein Exchange).

use franko_core::account::{AuthMethod, Security};

/// Ein vorgeschlagener Server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub security: Security,
    pub auth: Auth,
    /// Benutzername mit eingesetzten Platzhaltern.
    pub username: String,
}

/// Anmeldeverfahren laut Autoconfig.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Auth {
    /// Passwort (Franko wählt das beste Verfahren selbst).
    Password,
    /// CRAM-MD5 o. ä. („password-encrypted“).
    PasswordEncrypted,
    OAuth2,
    ClientCertificate,
    None,
}

impl Auth {
    /// Franko-Verfahren für die Kontoeinstellungen.
    ///
    /// OAuth2 bleibt „Automatisch“: Ohne Client-ID (Franko bringt keine mit) geht es nicht; der
    /// Assistent sieht an [`Auth::OAuth2`], dass er die Anmeldung im Browser anbieten kann, und
    /// stellt erst um, wenn Anmeldeseite, Token-Adresse und Client-ID eingetragen sind.
    pub fn method(self) -> AuthMethod {
        match self {
            Auth::PasswordEncrypted => AuthMethod::CramMd5,
            Auth::ClientCertificate => AuthMethod::External,
            Auth::Password | Auth::OAuth2 | Auth::None => AuthMethod::Automatic,
        }
    }
}

/// Ergebnis einer Konfigurationsdatei.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    pub display_name: Option<String>,
    /// IMAP-Server in der Reihenfolge der Datei (die erste ist die Empfehlung).
    pub imap: Vec<Server>,
    pub smtp: Vec<Server>,
}

/// Fehler beim Lesen.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("kein gültiges XML: {0}")]
    Xml(String),
    #[error("keine Autoconfig-Datei (Wurzel ist nicht clientConfig)")]
    NotAutoconfig,
}

/// Setzt `%EMAILADDRESS%`, `%EMAILLOCALPART%` und `%EMAILDOMAIN%` ein.
pub fn fill(template: &str, address: &str) -> String {
    let (local, domain) = address.rsplit_once('@').unwrap_or((address, ""));
    template
        .replace("%EMAILADDRESS%", address)
        .replace("%EMAILLOCALPART%", local)
        .replace("%EMAILDOMAIN%", domain)
}

/// Liest eine Autoconfig-Datei für `address`.
pub fn parse(xml: &str, address: &str) -> Result<Config, Error> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| Error::Xml(e.to_string()))?;
    let root = doc.root_element();
    if root.tag_name().name() != "clientConfig" {
        return Err(Error::NotAutoconfig);
    }
    let mut config = Config::default();
    let Some(provider) = root.children().find(|n| n.has_tag_name("emailProvider")) else {
        return Ok(config);
    };
    for node in provider.children().filter(roxmltree::Node::is_element) {
        match node.tag_name().name() {
            "displayName" if config.display_name.is_none() => {
                config.display_name = text(node).map(str::to_owned);
            }
            "incomingServer" if node.attribute("type") == Some("imap") => {
                if let Some(s) = server(node, address, 993, 143) {
                    config.imap.push(s);
                }
            }
            "outgoingServer" if node.attribute("type") == Some("smtp") => {
                if let Some(s) = server(node, address, 465, 587) {
                    config.smtp.push(s);
                }
            }
            _ => {}
        }
    }
    Ok(config)
}

fn text<'a>(node: roxmltree::Node<'a, '_>) -> Option<&'a str> {
    node.text().map(str::trim).filter(|t| !t.is_empty())
}

fn child<'a>(node: roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.children()
        .find(|n| n.has_tag_name(name))
        .and_then(text)
}

fn server(
    node: roxmltree::Node<'_, '_>,
    address: &str,
    tls_port: u16,
    plain_port: u16,
) -> Option<Server> {
    let host = fill(child(node, "hostname")?, address).to_ascii_lowercase();
    if host.is_empty() || host.contains(char::is_whitespace) {
        return None;
    }
    let security = match child(node, "socketType")
        .map(str::to_ascii_uppercase)
        .as_deref()
    {
        Some("SSL" | "TLS") => Security::Tls,
        Some("STARTTLS") => Security::StartTls,
        Some("PLAIN") => Security::None,
        // Ohne Angabe: der sichere Weg.
        None => Security::Tls,
        Some(_) => return None,
    };
    let port = match child(node, "port").map(str::parse::<u16>) {
        Some(Ok(p)) if p > 0 => p,
        Some(_) => return None,
        None if security == Security::Tls => tls_port,
        None => plain_port,
    };
    // Mehrere <authentication> möglich: das erste, das Franko kann.
    let mut auth = None;
    for a in node.children().filter(|n| n.has_tag_name("authentication")) {
        let found = match text(a) {
            Some("password-cleartext" | "plain") => Some(Auth::Password),
            Some("password-encrypted" | "secure") => Some(Auth::PasswordEncrypted),
            Some("OAuth2") => Some(Auth::OAuth2),
            Some("TLS-client-cert") => Some(Auth::ClientCertificate),
            Some("none") => Some(Auth::None),
            _ => None,
        };
        if found.is_some() {
            auth = found;
            break;
        }
    }
    Some(Server {
        host,
        port,
        security,
        auth: auth.unwrap_or(Auth::Password),
        username: child(node, "username").map_or_else(|| address.to_owned(), |u| fill(u, address)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const POSTEO: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<clientConfig version="1.1">
  <emailProvider id="posteo.de">
    <domain>posteo.de</domain>
    <displayName>Posteo</displayName>
    <incomingServer type="pop3">
      <hostname>posteo.de</hostname><port>995</port><socketType>SSL</socketType>
      <authentication>password-cleartext</authentication><username>%EMAILADDRESS%</username>
    </incomingServer>
    <incomingServer type="imap">
      <hostname>posteo.de</hostname>
      <port>993</port>
      <socketType>SSL</socketType>
      <authentication>password-cleartext</authentication>
      <username>%EMAILADDRESS%</username>
    </incomingServer>
    <incomingServer type="imap">
      <hostname>posteo.de</hostname>
      <port>143</port>
      <socketType>STARTTLS</socketType>
      <authentication>password-cleartext</authentication>
      <username>%EMAILADDRESS%</username>
    </incomingServer>
    <outgoingServer type="smtp">
      <hostname>posteo.de</hostname>
      <port>465</port>
      <socketType>SSL</socketType>
      <authentication>password-cleartext</authentication>
      <username>%EMAILADDRESS%</username>
    </outgoingServer>
  </emailProvider>
</clientConfig>"#;

    #[test]
    fn reads_imap_and_smtp_skips_pop() {
        let c = parse(POSTEO, "anna@posteo.de").unwrap();
        assert_eq!(c.display_name.as_deref(), Some("Posteo"));
        assert_eq!(c.imap.len(), 2);
        assert_eq!(
            c.imap[0],
            Server {
                host: "posteo.de".into(),
                port: 993,
                security: Security::Tls,
                auth: Auth::Password,
                username: "anna@posteo.de".into(),
            }
        );
        assert_eq!(c.imap[1].security, Security::StartTls);
        assert_eq!(c.smtp[0].port, 465);
    }

    #[test]
    fn placeholders() {
        assert_eq!(fill("%EMAILLOCALPART%", "anna@example.org"), "anna");
        assert_eq!(
            fill("mail.%EMAILDOMAIN%", "anna@example.org"),
            "mail.example.org"
        );
        let xml = r#"<clientConfig><emailProvider id="x">
            <incomingServer type="imap"><hostname>IMAP.%EMAILDOMAIN%</hostname>
            <socketType>STARTTLS</socketType><username>%EMAILLOCALPART%</username>
            <authentication>GSSAPI</authentication><authentication>OAuth2</authentication>
            </incomingServer></emailProvider></clientConfig>"#;
        let c = parse(xml, "anna@example.org").unwrap();
        assert_eq!(c.imap[0].host, "imap.example.org");
        assert_eq!(c.imap[0].port, 143, "Standardport zu STARTTLS");
        assert_eq!(c.imap[0].username, "anna");
        assert_eq!(c.imap[0].auth, Auth::OAuth2, "erstes bekanntes Verfahren");
        assert_eq!(
            Auth::OAuth2.method(),
            AuthMethod::Automatic,
            "ohne Client-ID nicht"
        );
        assert_eq!(Auth::ClientCertificate.method(), AuthMethod::External);
    }

    #[test]
    fn broken_files_are_tolerated_or_rejected_cleanly() {
        assert!(matches!(
            parse("<clientConfig><emailProvider>", "a@b"),
            Err(Error::Xml(_))
        ));
        assert_eq!(
            parse("<html><body>404</body></html>", "a@b"),
            Err(Error::NotAutoconfig)
        );
        assert_eq!(parse("<clientConfig/>", "a@b"), Ok(Config::default()));
        let xml = r#"<clientConfig><emailProvider id="x">
            <incomingServer type="imap"><hostname>ok.example</hostname><port>abc</port></incomingServer>
            <incomingServer type="imap"><hostname>ok.example</hostname><socketType>weird</socketType></incomingServer>
            <incomingServer type="imap"><port>993</port></incomingServer>
            <incomingServer type="imap"><hostname>good.example</hostname><unknown>x</unknown></incomingServer>
            </emailProvider></clientConfig>"#;
        let c = parse(xml, "a@b").unwrap();
        assert_eq!(c.imap.len(), 1, "nur der brauchbare Server");
        assert_eq!(c.imap[0].host, "good.example");
        assert_eq!(c.imap[0].port, 993);
        assert_eq!(c.imap[0].security, Security::Tls);
    }

    #[test]
    fn plain_is_marked_as_unencrypted() {
        let xml = r#"<clientConfig><emailProvider id="x">
            <outgoingServer type="smtp"><hostname>smtp.example</hostname><port>25</port>
            <socketType>plain</socketType></outgoingServer></emailProvider></clientConfig>"#;
        let c = parse(xml, "a@b").unwrap();
        assert_eq!(c.smtp[0].security, Security::None);
    }
}
