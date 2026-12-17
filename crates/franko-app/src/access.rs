//! Zugang zu einem Server (M13): Passwort, OAuth2-Zugangs-Token oder Client-Zertifikat.
//!
//! Alles kommt aus dem Schlüsselbund bzw. der Zertifikatsdatei und wird im Hintergrund geladen
//! (`spawn_blocking`), nie im UI-Thread. Genutzt von der Sync-Engine (IMAP), dem Versand und dem
//! Größentest (SMTP) und dem Verbindungstest im Assistenten.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use franko_core::account::{Account, AuthMethod, ClientCert, Protocol, ServerConfig};
use franko_core::credentials::TokenSource;
use franko_core::i18n::{tr, trf};
use franko_core::secret::Secret;
use franko_discovery::tokens::{self, TokenStore};
use franko_net::ClientIdentity;
use franko_secrets::{SecretKey, SecretKind, SecretStore};

/// Was zum Anmelden an einem Server gebraucht wird.
#[derive(Clone)]
pub struct Access {
    /// Passwort bzw. das aktuelle Zugangs-Token; bei `EXTERNAL` leer.
    pub secret: Secret,
    /// Client-Zertifikat, falls eingerichtet.
    pub identity: Option<ClientIdentity>,
    /// OAuth2: erneuert das Token (Sync-Engine, Versand nach Ablehnung).
    pub tokens: Option<Arc<TokenStore>>,
}

impl std::fmt::Debug for Access {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Access")
            .field("identity", &self.identity.is_some())
            .field("tokens", &self.tokens.is_some())
            .finish_non_exhaustive()
    }
}

/// Warum es keinen Zugang gibt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// Kein Passwort gespeichert (Passwortabfrage zeigen).
    Password,
    /// OAuth2 ohne gültige Freigabe: Anmeldung im Browser nötig.
    Authorization(String),
    /// Sonstiger Fehler (Schlüsselbund, Zertifikatsdatei) als Satz für die Anzeige.
    Failed(String),
}

impl Missing {
    pub fn message(&self) -> String {
        match self {
            Missing::Password => tr("Kein Passwort gespeichert.").to_owned(),
            Missing::Authorization(m) | Missing::Failed(m) => m.clone(),
        }
    }
}

/// Lädt den Zugang zu einem Server des Kontos.
pub async fn load(
    secrets: Arc<dyn SecretStore>,
    account: Account,
    protocol: Protocol,
) -> Result<Access, Missing> {
    let server = account.server(protocol).clone();
    let identity = match &server.client_cert {
        Some(cert) => Some(load_identity(secrets.clone(), &account, protocol, cert).await?),
        None => None,
    };
    match server.auth {
        AuthMethod::External => Ok(Access {
            secret: Secret::default(),
            identity,
            tokens: None,
        }),
        AuthMethod::OAuth2 => {
            let store = token_store(secrets, &account).await?;
            let token = store
                .access_token(false)
                .await
                .map_err(|e| Missing::Authorization(e.to_string()))?;
            Ok(Access {
                secret: token,
                identity,
                tokens: Some(store),
            })
        }
        _ => {
            let key = SecretKey::new(account.id.clone(), protocol);
            let secret = blocking(move || secrets.get(&key))
                .await
                .map_err(Missing::Failed)?
                .ok_or(Missing::Password)?;
            Ok(Access {
                secret,
                identity,
                tokens: None,
            })
        }
    }
}

/// Token-Speicher des Kontos (Anbieterdaten plus Client-Secret aus dem Schlüsselbund).
pub async fn token_store(
    secrets: Arc<dyn SecretStore>,
    account: &Account,
) -> Result<Arc<TokenStore>, Missing> {
    let (s, a) = (secrets.clone(), account.clone());
    let provider =
        blocking(move || tokens::load_provider(&a, s.as_ref()).map_err(|e| e.to_string()))
            .await
            .map_err(Missing::Failed)?;
    TokenStore::new(
        account.id.clone(),
        account.display_name.clone(),
        provider,
        secrets,
    )
    .map(Arc::new)
    .map_err(|e| Missing::Failed(e.to_string()))
}

/// Nur das Client-Zertifikat eines Servers (für Verbindungen ohne Anmeldung, etwa die Abfrage
/// des Größenlimits).
pub async fn client_identity(
    secrets: Arc<dyn SecretStore>,
    account: &Account,
    protocol: Protocol,
) -> Option<ClientIdentity> {
    let cert = account.server(protocol).client_cert.clone()?;
    load_identity(secrets, account, protocol, &cert).await.ok()
}

async fn load_identity(
    secrets: Arc<dyn SecretStore>,
    account: &Account,
    protocol: Protocol,
    cert: &ClientCert,
) -> Result<ClientIdentity, Missing> {
    let key = SecretKey::client_cert(account.id.clone(), protocol);
    let cert = cert.clone();
    blocking(move || {
        let passphrase = secrets.get(&key).map_err(|e| e.to_string())?;
        ClientIdentity::load(&cert, passphrase.as_ref()).map_err(|e| {
            trf(
                "Client-Zertifikat nicht lesbar: {error}",
                &[("error", &e.to_string())],
            )
        })
    })
    .await
    .map_err(Missing::Failed)
}

/// IMAP-Einstellungen samt Client-Zertifikat.
pub fn imap_config(server: &ServerConfig, access: &Access) -> franko_imap::ImapConfig {
    let mut cfg = franko_imap::ImapConfig::from_server(server);
    cfg.trust.client = access.identity.clone();
    cfg
}

/// SMTP-Einstellungen samt Client-Zertifikat.
pub fn smtp_config(server: &ServerConfig, access: &Access) -> franko_smtp::SmtpConfig {
    let mut cfg = franko_smtp::SmtpConfig::from_server(server);
    cfg.trust.client = access.identity.clone();
    cfg
}

/// Client-Zertifikat für ein neues oder geändertes Konto übernehmen: Geschützte Dateien
/// (PKCS#12, verschlüsseltes PEM) bleiben, wo sie sind, ihre Passphrase geht in den Schlüsselbund.
/// Ein **ungeschützter** Schlüssel wird nicht als Verweis übernommen: Franko legt im
/// Datenverzeichnis eine verschlüsselte PKCS#12-Kopie mit zufälliger Passphrase an (ADR 0017).
/// Blockiert – nur im Hintergrund aufrufen.
pub fn adopt_client_cert(
    secrets: &dyn SecretStore,
    account: &Account,
    protocol: Protocol,
    cert: &ClientCert,
    passphrase: Option<&Secret>,
    data_dir: Option<&Path>,
) -> Result<ClientCert, String> {
    let identity = ClientIdentity::load(cert, passphrase).map_err(|e| {
        trf(
            "Client-Zertifikat nicht lesbar: {error}",
            &[("error", &e.to_string())],
        )
    })?;
    let key = SecretKey::client_cert(account.id.clone(), protocol);
    if identity.protected() {
        if let Some(p) = passphrase {
            secrets
                .set(&key, &account.display_name, p)
                .map_err(|e| e.to_string())?;
        }
        return Ok(cert.clone());
    }
    let Some(data_dir) = data_dir else {
        return Err(
            tr("Kein Datenverzeichnis für die geschützte Kopie des Zertifikats.").to_owned(),
        );
    };
    let fresh = franko_net::random_passphrase();
    let p12 = identity.to_pkcs12(&fresh).map_err(|e| e.to_string())?;
    let path = cert_copy(data_dir, account, protocol);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    write_private(&path, &p12).map_err(|e| e.to_string())?;
    secrets
        .set(&key, &account.display_name, &fresh)
        .map_err(|e| e.to_string())?;
    tracing::info!(konto = %account.id, "Client-Zertifikat als geschützte Kopie abgelegt");
    Ok(ClientCert {
        path,
        key_path: None,
    })
}

/// Pfad der geschützten Kopie eines Client-Zertifikats.
fn cert_copy(data_dir: &Path, account: &Account, protocol: Protocol) -> PathBuf {
    data_dir
        .join("client-certs")
        .join(format!("{}-{}.p12", account.id, protocol.key()))
}

/// Löscht die geschützten Kopien der Client-Zertifikate eines entfernten Kontos.
pub fn forget_cert_copies(data_dir: &Path, account: &Account) {
    for protocol in [Protocol::Imap, Protocol::Smtp] {
        let path = cert_copy(data_dir, account, protocol);
        match std::fs::remove_file(&path) {
            Ok(()) => tracing::info!(konto = %account.id, "Zertifikatskopie gelöscht"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => tracing::warn!(error = %e, "Zertifikatskopie nicht gelöscht"),
        }
    }
}

/// Datei nur für den Benutzer lesbar anlegen.
fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt as _;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(data)
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, data)
    }
}

/// Entfernt alle Geheimnisse eines Kontos (Passwörter, Zertifikat-Passphrasen, OAuth2).
/// Blockiert – nur im Hintergrund aufrufen.
pub fn forget_account(secrets: &dyn SecretStore, account: &Account) -> Result<(), String> {
    let id = account.id.clone();
    let mut keys = Vec::new();
    for p in [Protocol::Imap, Protocol::Smtp] {
        keys.push(SecretKey::new(id.clone(), p));
        keys.push(SecretKey::client_cert(id.clone(), p));
    }
    for kind in [
        SecretKind::OAuth2Refresh,
        SecretKind::OAuth2Access,
        SecretKind::OAuth2ClientSecret,
    ] {
        keys.push(SecretKey::oauth2(id.clone(), kind));
    }
    let mut first_error = None;
    for key in keys {
        if let Err(e) = secrets.delete(&key) {
            first_error.get_or_insert(e.to_string());
        }
    }
    first_error.map_or(Ok(()), Err)
}

async fn blocking<T: Send + 'static, E: ToString>(
    job: impl FnOnce() -> Result<T, E> + Send + 'static,
) -> Result<T, String> {
    match tokio::task::spawn_blocking(move || job().map_err(|e| e.to_string())).await {
        Ok(r) => r,
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use franko_core::account::Identity;
    use franko_secrets::MemoryStore;

    fn account() -> Account {
        let mut a = Account {
            display_name: "Arbeit".into(),
            ..Account::default()
        };
        a.identities.push(Identity {
            address: "tim@example.org".into(),
            ..Identity::default()
        });
        a
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("franko-access-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    #[test]
    fn protected_file_keeps_its_path_and_the_passphrase_goes_to_the_keyring() {
        let store = Arc::new(MemoryStore::default());
        let mut a = account();
        let cert = ClientCert {
            path: franko_net::testing::fixtures_dir().join("client.p12"),
            key_path: None,
        };
        let pass = Secret::new("franko-test");
        let adopted =
            adopt_client_cert(store.as_ref(), &a, Protocol::Imap, &cert, Some(&pass), None)
                .unwrap();
        assert_eq!(adopted, cert);
        let key = SecretKey::client_cert(a.id.clone(), Protocol::Imap);
        assert_eq!(store.get(&key).unwrap().unwrap().expose(), "franko-test");

        // Die Engine lädt Passwort und Zertifikat.
        a.imap.client_cert = Some(adopted);
        store
            .set(
                &SecretKey::new(a.id.clone(), Protocol::Imap),
                "Arbeit",
                &Secret::new("pw"),
            )
            .unwrap();
        let access = rt()
            .block_on(load(store.clone(), a.clone(), Protocol::Imap))
            .unwrap();
        assert_eq!(access.secret.expose(), "pw");
        assert!(access.identity.is_some());
        assert!(imap_config(&a.imap, &access).trust.client.is_some());

        forget_account(store.as_ref(), &a).unwrap();
        assert!(store.get(&key).unwrap().is_none());
        assert!(matches!(
            rt().block_on(load(store, a, Protocol::Imap)),
            Err(Missing::Failed(_))
        ));
    }

    #[test]
    fn unprotected_key_becomes_a_protected_copy() {
        let store = Arc::new(MemoryStore::default());
        let a = account();
        let fixtures = franko_net::testing::fixtures_dir();
        let cert = ClientCert {
            path: fixtures.join("client.crt"),
            key_path: Some(fixtures.join("client.key")),
        };
        // Ohne Datenverzeichnis keine Kopie.
        assert!(adopt_client_cert(store.as_ref(), &a, Protocol::Smtp, &cert, None, None).is_err());

        let dir = temp_dir("copy");
        let adopted =
            adopt_client_cert(store.as_ref(), &a, Protocol::Smtp, &cert, None, Some(&dir)).unwrap();
        assert!(adopted.path.starts_with(dir.join("client-certs")));
        assert!(adopted.key_path.is_none());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&adopted.path)
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // Die Kopie ist geschützt; die zufällige Passphrase liegt im Schlüsselbund.
        let pass = store
            .get(&SecretKey::client_cert(a.id.clone(), Protocol::Smtp))
            .unwrap()
            .unwrap();
        assert!(ClientIdentity::load(&adopted, None).is_err());
        let identity = ClientIdentity::load(&adopted, Some(&pass)).unwrap();
        assert!(identity.protected());

        forget_cert_copies(&dir, &a);
        assert!(!adopted.path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_password_and_external_sign_in() {
        let store = Arc::new(MemoryStore::default());
        let mut a = account();
        assert!(matches!(
            rt().block_on(load(store.clone(), a.clone(), Protocol::Imap)),
            Err(Missing::Password)
        ));
        a.imap.auth = AuthMethod::External;
        let access = rt().block_on(load(store, a, Protocol::Imap)).unwrap();
        assert!(access.secret.is_empty());
    }
}
