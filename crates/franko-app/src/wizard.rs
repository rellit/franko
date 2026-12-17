//! Assistent „Konto hinzufügen“: Zustand und Ablauf (die Ansicht liegt in `ui::account_window`).
//!
//! Der Verbindungstest und das Speichern der Passwörter laufen als Tasks im Hintergrund; der
//! UI-Thread berührt weder Netz noch Schlüsselbund.

use std::sync::Arc;

use franko_core::account::{
    Account, AccountId, AuthMethod, CertFingerprint, Identity, Protocol, Security, ServerConfig,
};
use franko_core::i18n::{tr, trf};
use franko_core::secret::Secret;
use franko_net::{CertInfo, NetError};
use franko_secrets::{SecretKey, SecretStore};
use zeroize::Zeroize;

/// Eingabefelder mit Text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    Address,
    Password,
    SmtpPassword,
    Host(Protocol),
    Port(Protocol),
    Username(Protocol),
}

/// Stand des Verbindungstests eines Servers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TestStatus {
    #[default]
    Idle,
    Running,
    Ok(String),
    Failed(String),
}

/// Ergebnis eines Verbindungstests.
#[derive(Debug, Clone)]
pub enum TestOutcome {
    Ok(String),
    Failed(String),
    Untrusted(Box<CertInfo>),
}

#[derive(Debug, Clone)]
pub enum WizardMessage {
    Edit(Field, String),
    Security(Protocol, Security),
    Auth(Protocol, AuthMethod),
    SmtpSamePassword(bool),
    PlaintextAck(bool),
    Test,
    TestDone(Protocol, TestOutcome),
    TrustCertificate,
    RejectCertificate,
    Finish,
    Saved(Result<(), String>),
    Cancel,
}

/// Angaben zu einem Server, wie im Formular eingegeben.
#[derive(Debug, Clone)]
pub struct ServerDraft {
    pub host: String,
    pub port: String,
    pub security: Security,
    pub auth: AuthMethod,
    pub username: String,
    pub trusted: Vec<CertFingerprint>,
    pub status: TestStatus,
    username_follows_address: bool,
}

impl ServerDraft {
    fn new(protocol: Protocol) -> Self {
        Self {
            host: String::new(),
            port: Security::Tls.default_port(protocol).to_string(),
            security: Security::Tls,
            auth: AuthMethod::Automatic,
            username: String::new(),
            trusted: Vec::new(),
            status: TestStatus::Idle,
            username_follows_address: true,
        }
    }

    /// Wechselt die Verschlüsselung; ein Standard-Port wandert mit.
    fn set_security(&mut self, protocol: Protocol, security: Security) {
        let old_default = self.security.default_port(protocol).to_string();
        if self.port.trim().is_empty() || self.port.trim() == old_default {
            self.port = security.default_port(protocol).to_string();
        }
        self.security = security;
        self.status = TestStatus::Idle;
    }

    fn to_config(&self, protocol: Protocol) -> Result<ServerConfig, String> {
        let port = self
            .port
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|p| *p > 0)
            .ok_or_else(|| {
                trf(
                    "{server}: Port muss eine Zahl zwischen 1 und 65535 sein",
                    &[("server", &label(protocol))],
                )
            })?;
        Ok(ServerConfig {
            host: self.host.trim().to_owned(),
            port,
            security: self.security,
            auth: self.auth,
            username: self.username.trim().to_owned(),
            trusted_certs: self.trusted.clone(),
            client_cert: None,
        })
    }
}

fn label(protocol: Protocol) -> &'static str {
    tr(match protocol {
        Protocol::Imap => "Posteingang (IMAP)",
        Protocol::Smtp => "Postausgang (SMTP)",
    })
}

/// Der Assistent.
#[derive(Debug)]
pub struct Wizard {
    pub name: String,
    pub address: String,
    pub password: String,
    pub smtp_password: String,
    pub smtp_same_password: bool,
    pub imap: ServerDraft,
    pub smtp: ServerDraft,
    pub plaintext_ack: bool,
    /// Abgelehnte Zertifikate, die auf eine Entscheidung warten (das erste wird gezeigt).
    pub pending_certs: Vec<(Protocol, Box<CertInfo>)>,
    /// Was vor Test oder Speichern noch fehlt.
    pub problems: Vec<String>,
    pub saving: bool,
    /// Konto, dessen Passwörter gerade gespeichert werden.
    pub pending_account: Option<Account>,
}

impl Default for Wizard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Wizard {
    fn drop(&mut self) {
        self.password.zeroize();
        self.smtp_password.zeroize();
    }
}

impl Wizard {
    pub fn new() -> Self {
        Self {
            name: String::new(),
            address: String::new(),
            password: String::new(),
            smtp_password: String::new(),
            smtp_same_password: true,
            imap: ServerDraft::new(Protocol::Imap),
            smtp: ServerDraft::new(Protocol::Smtp),
            plaintext_ack: false,
            pending_certs: Vec::new(),
            problems: Vec::new(),
            saving: false,
            pending_account: None,
        }
    }

    pub fn server(&self, protocol: Protocol) -> &ServerDraft {
        match protocol {
            Protocol::Imap => &self.imap,
            Protocol::Smtp => &self.smtp,
        }
    }

    pub fn server_mut(&mut self, protocol: Protocol) -> &mut ServerDraft {
        match protocol {
            Protocol::Imap => &mut self.imap,
            Protocol::Smtp => &mut self.smtp,
        }
    }

    pub fn password_for(&self, protocol: Protocol) -> Secret {
        match protocol {
            Protocol::Smtp if !self.smtp_same_password => Secret::new(self.smtp_password.clone()),
            _ => Secret::new(self.password.clone()),
        }
    }

    /// Mindestens ein Server ist auf „Keine Verschlüsselung“ gestellt.
    pub fn plaintext_chosen(&self) -> bool {
        self.imap.security == Security::None || self.smtp.security == Security::None
    }

    pub fn edit(&mut self, field: Field, value: String) {
        self.problems.clear();
        match field {
            Field::Name => self.name = value,
            Field::Address => {
                for server in [&mut self.imap, &mut self.smtp] {
                    if server.username_follows_address {
                        server.username = value.trim().to_owned();
                    }
                }
                self.address = value;
            }
            Field::Password => {
                self.password.zeroize();
                self.password = value;
                self.reset_status();
            }
            Field::SmtpPassword => {
                self.smtp_password.zeroize();
                self.smtp_password = value;
                self.smtp.status = TestStatus::Idle;
            }
            Field::Host(p) => {
                let s = self.server_mut(p);
                s.host = value;
                s.status = TestStatus::Idle;
            }
            Field::Port(p) => {
                let s = self.server_mut(p);
                s.port = value.chars().filter(char::is_ascii_digit).take(5).collect();
                s.status = TestStatus::Idle;
            }
            Field::Username(p) => {
                let s = self.server_mut(p);
                s.username_follows_address = false;
                s.username = value;
                s.status = TestStatus::Idle;
            }
        }
    }

    fn reset_status(&mut self) {
        self.imap.status = TestStatus::Idle;
        self.smtp.status = TestStatus::Idle;
    }

    pub fn set_security(&mut self, protocol: Protocol, security: Security) {
        self.server_mut(protocol).set_security(protocol, security);
        if !self.plaintext_chosen() {
            self.plaintext_ack = false;
        }
        self.problems.clear();
    }

    pub fn set_auth(&mut self, protocol: Protocol, auth: AuthMethod) {
        let s = self.server_mut(protocol);
        s.auth = auth;
        s.status = TestStatus::Idle;
    }

    /// Baut das Konto. Fehler sind fertige Sätze für die Anzeige.
    pub fn build(&self, id: AccountId, color: usize) -> Result<Account, Vec<String>> {
        let mut problems = Vec::new();
        let imap = self
            .imap
            .to_config(Protocol::Imap)
            .map_err(|e| problems.push(e));
        let smtp = self
            .smtp
            .to_config(Protocol::Smtp)
            .map_err(|e| problems.push(e));
        let (Ok(imap), Ok(smtp)) = (imap, smtp) else {
            return Err(problems);
        };
        let address = self.address.trim().to_owned();
        let name = self.name.trim().to_owned();
        let account = Account {
            id,
            display_name: if name.is_empty() {
                address.clone()
            } else {
                name.clone()
            },
            color,
            imap,
            smtp,
            identities: vec![Identity {
                name,
                address,
                reply_to: None,
                ..Identity::default()
            }],
            ..Account::default()
        };
        problems.extend(account.validate().iter().map(ToString::to_string));
        if problems.is_empty() {
            Ok(account)
        } else {
            Err(problems)
        }
    }

    /// Was vor Test oder Speichern noch fehlt (inklusive Passwort und Warnung).
    pub fn check_ready(&self) -> Vec<String> {
        let mut problems = match self.build(AccountId::from_random([0; 8]), 0) {
            Ok(_) => Vec::new(),
            Err(p) => p,
        };
        if self.password.is_empty() {
            problems.push(tr("Bitte gib dein Passwort ein.").into());
        }
        if !self.smtp_same_password && self.smtp_password.is_empty() {
            problems.push(tr("Bitte gib das Passwort für den Postausgang ein.").into());
        }
        if self.plaintext_chosen() && !self.plaintext_ack {
            problems.push(
                tr("Bitte bestätige die Warnung zur Verbindung ohne Verschlüsselung.").into(),
            );
        }
        problems
    }

    /// Startet den Test: setzt die Anzeige und liefert, was zu prüfen ist.
    pub fn begin_test(&mut self, protocols: &[Protocol]) -> Vec<(Protocol, ServerConfig, Secret)> {
        self.problems = self.check_ready();
        if !self.problems.is_empty() {
            return Vec::new();
        }
        let mut jobs = Vec::new();
        for p in protocols {
            if let Ok(cfg) = self.server(*p).to_config(*p) {
                self.server_mut(*p).status = TestStatus::Running;
                jobs.push((*p, cfg, self.password_for(*p)));
            }
        }
        jobs
    }

    pub fn apply_outcome(&mut self, protocol: Protocol, outcome: TestOutcome) {
        let status = match outcome {
            TestOutcome::Ok(summary) => TestStatus::Ok(summary),
            TestOutcome::Failed(message) => TestStatus::Failed(message),
            TestOutcome::Untrusted(info) => {
                let text = trf(
                    "Zertifikat nicht vertrauenswürdig: {problem}",
                    &[("problem", &info.problem)],
                );
                self.pending_certs.retain(|(p, _)| *p != protocol);
                self.pending_certs.push((protocol, info));
                TestStatus::Failed(text)
            }
        };
        self.server_mut(protocol).status = status;
    }

    /// Das Zertifikat, über das der Nutzer gerade entscheidet.
    pub fn current_certificate(&self) -> Option<&(Protocol, Box<CertInfo>)> {
        self.pending_certs.first()
    }

    /// „Diesem Zertifikat vertrauen“: pinnt es für jeden Server, der genau dieses Zertifikat
    /// vorgelegt hat. Liefert die Server, die neu getestet werden.
    pub fn trust_current(&mut self) -> Vec<Protocol> {
        let Some((_, info)) = self.pending_certs.first() else {
            return Vec::new();
        };
        let fp = info.fingerprint.clone();
        let mut retest = Vec::new();
        self.pending_certs.retain(|(p, i)| {
            if i.fingerprint == fp {
                retest.push(*p);
                false
            } else {
                true
            }
        });
        for p in &retest {
            let s = self.server_mut(*p);
            if !s.trusted.contains(&fp) {
                s.trusted.push(fp.clone());
            }
        }
        retest
    }

    /// „Abbrechen“ im Zertifikatsdialog.
    pub fn reject_current(&mut self) {
        if !self.pending_certs.is_empty() {
            self.pending_certs.remove(0);
        }
    }
}

/// Verbindungstest für einen Server (läuft im Hintergrund).
pub async fn run_test(protocol: Protocol, server: ServerConfig, password: Secret) -> TestOutcome {
    let result = match protocol {
        Protocol::Imap => {
            let cfg = franko_imap::ImapConfig::from_server(&server);
            franko_imap::test_connection(&cfg, &password)
                .await
                .map(|r| summary(r.tls_version, r.mechanism.map(|m| m.sasl_name())))
                .map_err(|e| match e {
                    franko_imap::ImapError::Net(NetError::Untrusted(info)) => Err(info),
                    other => Ok(other.to_string()),
                })
        }
        Protocol::Smtp => {
            let cfg = franko_smtp::SmtpConfig::from_server(&server);
            franko_smtp::test_connection(&cfg, &password)
                .await
                .map(|r| summary(r.tls_version, r.mechanism.map(|m| m.sasl_name())))
                .map_err(|e| match e {
                    franko_smtp::SmtpError::Net(NetError::Untrusted(info)) => Err(info),
                    other => Ok(other.to_string()),
                })
        }
    };
    match result {
        Ok(text) => TestOutcome::Ok(text),
        Err(Err(info)) => TestOutcome::Untrusted(info),
        Err(Ok(message)) => TestOutcome::Failed(message),
    }
}

fn summary(tls: Option<&'static str>, mechanism: Option<&'static str>) -> String {
    let tls = tls.unwrap_or_else(|| tr("ohne Verschlüsselung"));
    match mechanism {
        Some(m) => trf(
            "Verbunden · {tls} · Anmeldung mit {mechanism}",
            &[("tls", &tls), ("mechanism", &m)],
        ),
        None => trf("Verbunden · {tls} · ohne Anmeldung", &[("tls", &tls)]),
    }
}

/// Speichert die Passwörter des neuen Kontos (blockierend, daher in einem eigenen Thread).
pub async fn store_passwords(
    store: Arc<dyn SecretStore>,
    account: AccountId,
    account_name: String,
    imap: Secret,
    smtp: Secret,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        store
            .set(
                &SecretKey::new(account.clone(), Protocol::Imap),
                &account_name,
                &imap,
            )
            .map_err(|e| e.to_string())?;
        store
            .set(
                &SecretKey::new(account, Protocol::Smtp),
                &account_name,
                &smtp,
            )
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn filled() -> Wizard {
        let mut w = Wizard::new();
        w.edit(Field::Name, "Tim".into());
        w.edit(Field::Address, "tim@example.org".into());
        w.edit(Field::Password, "pw".into());
        w.edit(Field::Host(Protocol::Imap), "imap.example.org".into());
        w.edit(Field::Host(Protocol::Smtp), "smtp.example.org".into());
        w
    }

    #[test]
    fn username_follows_address_until_edited() {
        let mut w = filled();
        assert_eq!(w.imap.username, "tim@example.org");
        w.edit(Field::Username(Protocol::Smtp), "tim".into());
        w.edit(Field::Address, "tim@example.net".into());
        assert_eq!(w.imap.username, "tim@example.net");
        assert_eq!(w.smtp.username, "tim");
    }

    #[test]
    fn default_ports_follow_security() {
        let mut w = Wizard::new();
        assert_eq!(w.imap.port, "993");
        assert_eq!(w.smtp.port, "465");
        w.set_security(Protocol::Imap, Security::StartTls);
        w.set_security(Protocol::Smtp, Security::StartTls);
        assert_eq!((w.imap.port.as_str(), w.smtp.port.as_str()), ("143", "587"));
        w.edit(Field::Port(Protocol::Imap), "1993x".into());
        assert_eq!(w.imap.port, "1993");
        w.set_security(Protocol::Imap, Security::Tls);
        assert_eq!(w.imap.port, "1993");
    }

    #[test]
    fn ready_check_names_missing_things() {
        let w = Wizard::new();
        let problems = w.check_ready();
        assert!(
            problems.iter().any(|p| p.contains("Passwort")),
            "{problems:?}"
        );
        assert!(
            problems.iter().any(|p| p.contains("Adresse")),
            "{problems:?}"
        );
        let mut w = filled();
        assert!(w.check_ready().is_empty(), "{:?}", w.check_ready());
        w.set_security(Protocol::Smtp, Security::None);
        assert!(w.check_ready()[0].contains("Warnung"));
        w.plaintext_ack = true;
        assert!(w.check_ready().is_empty());
        w.set_security(Protocol::Smtp, Security::Tls);
        assert!(
            !w.plaintext_ack,
            "Bestätigung verfällt ohne unverschlüsselten Server"
        );
    }

    #[test]
    fn built_account_has_no_password() {
        let w = filled();
        let a = w.build(AccountId::from_random([1; 8]), 3).unwrap();
        assert_eq!(a.display_name, "Tim");
        assert_eq!(a.color, 3);
        assert_eq!(a.address(), Some("tim@example.org"));
        let mut s = franko_core::settings::Settings::default();
        s.upsert_account(a);
        assert!(!s.to_toml().unwrap().contains("\"pw\""));
    }

    #[test]
    fn trusting_pins_every_server_with_that_certificate() {
        let mut w = filled();
        let info = |fp: u8, problem| {
            Box::new(CertInfo {
                problem,
                subject: "CN=localhost".into(),
                issuer: "CN=x".into(),
                not_before: "2026-01-01".into(),
                not_after: "2027-01-01".into(),
                fingerprint: CertFingerprint::from_sha256(&[fp; 32]),
            })
        };
        w.apply_outcome(
            Protocol::Imap,
            TestOutcome::Untrusted(info(1, franko_net::CertProblem::SelfSigned)),
        );
        w.apply_outcome(
            Protocol::Smtp,
            TestOutcome::Untrusted(info(1, franko_net::CertProblem::SelfSigned)),
        );
        assert_eq!(w.current_certificate().unwrap().0, Protocol::Imap);
        assert_eq!(w.trust_current(), vec![Protocol::Imap, Protocol::Smtp]);
        assert!(w.current_certificate().is_none());
        assert_eq!(w.imap.trusted.len(), 1);
        assert_eq!(w.smtp.trusted, w.imap.trusted);

        w.apply_outcome(
            Protocol::Smtp,
            TestOutcome::Untrusted(info(2, franko_net::CertProblem::Expired)),
        );
        w.reject_current();
        assert!(w.current_certificate().is_none());
        assert_eq!(w.smtp.trusted.len(), 1);
    }
}
