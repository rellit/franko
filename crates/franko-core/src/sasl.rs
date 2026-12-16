//! SASL-Anmeldeverfahren (eigene Implementierung, M02) und die Auswahl des stärksten Verfahrens.
//!
//! Alles hier ist reine Logik ohne Netz: Die Transportschicht (IMAP `AUTHENTICATE`, SMTP `AUTH`)
//! reicht Server-Nachrichten herein und schickt die Antworten hinaus; Base64 macht der Transport.
//! Zufall (Client-Nonce) und Channel-Binding-Daten liefert der Aufrufer.

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use hmac::digest::core_api::BlockSizeUser;
use hmac::digest::{Digest, KeyInit};
use hmac::{Mac, SimpleHmac};

use crate::account::AuthMethod;
use crate::i18n::{tr, trf};
use crate::secret::Secret;

/// Ein SASL-Verfahren bzw. der IMAP-`LOGIN`-Befehl.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mechanism {
    ScramSha256Plus,
    ScramSha256,
    ScramSha1Plus,
    ScramSha1,
    Plain,
    Login,
    /// IMAP-Befehl `LOGIN user pass` – kein SASL.
    ImapLogin,
    CramMd5,
}

impl Mechanism {
    /// Name auf dem Draht (`AUTH=…` bzw. `AUTHENTICATE …`).
    pub fn sasl_name(self) -> &'static str {
        match self {
            Mechanism::ScramSha256Plus => "SCRAM-SHA-256-PLUS",
            Mechanism::ScramSha256 => "SCRAM-SHA-256",
            Mechanism::ScramSha1Plus => "SCRAM-SHA-1-PLUS",
            Mechanism::ScramSha1 => "SCRAM-SHA-1",
            Mechanism::Plain => "PLAIN",
            Mechanism::Login => "LOGIN",
            Mechanism::ImapLogin => "IMAP-LOGIN",
            Mechanism::CramMd5 => "CRAM-MD5",
        }
    }

    fn from_choice(choice: AuthMethod) -> Option<Self> {
        Some(match choice {
            AuthMethod::Automatic => return None,
            AuthMethod::ScramSha256Plus => Mechanism::ScramSha256Plus,
            AuthMethod::ScramSha256 => Mechanism::ScramSha256,
            AuthMethod::ScramSha1Plus => Mechanism::ScramSha1Plus,
            AuthMethod::ScramSha1 => Mechanism::ScramSha1,
            AuthMethod::Plain => Mechanism::Plain,
            AuthMethod::Login => Mechanism::Login,
            AuthMethod::ImapLogin => Mechanism::ImapLogin,
            AuthMethod::CramMd5 => Mechanism::CramMd5,
        })
    }

    fn needs_channel_binding(self) -> bool {
        matches!(self, Mechanism::ScramSha256Plus | Mechanism::ScramSha1Plus)
    }

    /// Verfahren, bei denen das Passwort selbst über die Leitung geht.
    fn sends_cleartext_password(self) -> bool {
        matches!(
            self,
            Mechanism::Plain | Mechanism::Login | Mechanism::ImapLogin
        )
    }
}

impl fmt::Display for Mechanism {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.sasl_name())
    }
}

/// Was der Server anbietet.
#[derive(Debug, Clone, Default)]
pub struct ServerOffer {
    /// SASL-Namen in Großbuchstaben (aus `AUTH=…` bzw. EHLO `AUTH …`).
    pub sasl: Vec<String>,
    /// Der Server kennt einen eigenen Login-Befehl (IMAP `LOGIN`) und hat ihn nicht gesperrt
    /// (`LOGINDISABLED`).
    pub login_command: bool,
}

impl ServerOffer {
    pub fn offers(&self, mechanism: Mechanism) -> bool {
        match mechanism {
            Mechanism::ImapLogin => self.login_command,
            m => self
                .sasl
                .iter()
                .any(|s| s.eq_ignore_ascii_case(m.sasl_name())),
        }
    }
}

/// Umstände der Verbindung, die die Auswahl beeinflussen.
#[derive(Debug, Clone, Copy)]
pub struct SelectContext {
    /// Die Verbindung ist per TLS geschützt.
    pub tls: bool,
    /// Der Nutzer hat eine unverschlüsselte Verbindung ausdrücklich gewählt (mit Warnung).
    pub plaintext_confirmed: bool,
    /// Channel-Binding-Daten (`tls-exporter`) sind verfügbar.
    pub channel_binding: bool,
}

/// Reihenfolge für „Automatisch“: stärkstes zuerst. CRAM-MD5 nur auf ausdrücklichen Wunsch.
const AUTOMATIC_ORDER: [Mechanism; 7] = [
    Mechanism::ScramSha256Plus,
    Mechanism::ScramSha256,
    Mechanism::ScramSha1Plus,
    Mechanism::ScramSha1,
    Mechanism::Plain,
    Mechanism::Login,
    Mechanism::ImapLogin,
];

/// Warum kein Verfahren gewählt werden konnte.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SelectError {
    #[error("{}", tr("Der Server bietet kein passendes Anmeldeverfahren an"))]
    NothingSuitable,
    #[error("{}", trf(
        "Der Server bietet das gewählte Verfahren {mechanism} nicht an",
        &[("mechanism", .0)]
    ))]
    NotOffered(Mechanism),
    #[error("{}", trf(
        "{mechanism} braucht Channel Binding, das diese Verbindung nicht liefert (TLS 1.3 nötig)",
        &[("mechanism", .0)]
    ))]
    NoChannelBinding(Mechanism),
    #[error("{}", trf(
        "{mechanism} würde das Passwort unverschlüsselt senden",
        &[("mechanism", .0)]
    ))]
    CleartextRefused(Mechanism),
}

/// Wählt das Verfahren: fest eingestellt oder das stärkste angebotene.
pub fn select(
    offer: &ServerOffer,
    choice: AuthMethod,
    ctx: SelectContext,
) -> Result<Mechanism, SelectError> {
    let cleartext_ok = ctx.tls || ctx.plaintext_confirmed;
    let usable = |m: Mechanism| -> Result<(), SelectError> {
        if !offer.offers(m) {
            return Err(SelectError::NotOffered(m));
        }
        if m.needs_channel_binding() && !ctx.channel_binding {
            return Err(SelectError::NoChannelBinding(m));
        }
        if m.sends_cleartext_password() && !cleartext_ok {
            return Err(SelectError::CleartextRefused(m));
        }
        Ok(())
    };
    match Mechanism::from_choice(choice) {
        Some(fixed) => usable(fixed).map(|()| fixed),
        None => AUTOMATIC_ORDER
            .into_iter()
            .find(|m| usable(*m).is_ok())
            .ok_or(SelectError::NothingSuitable),
    }
}

// ------------------------------------------------------------------------------------------------
// Einfache Verfahren

/// PLAIN (RFC 4616): `\0benutzer\0passwort` (ohne Autorisierungs-Identität).
pub fn plain_response(username: &str, password: &Secret) -> Vec<u8> {
    let mut out = Vec::with_capacity(username.len() + password.expose().len() + 2);
    out.push(0);
    out.extend_from_slice(username.as_bytes());
    out.push(0);
    out.extend_from_slice(password.expose().as_bytes());
    out
}

/// CRAM-MD5 (RFC 2195): `benutzer hex(HMAC-MD5(passwort, challenge))`.
pub fn cram_md5_response(username: &str, password: &Secret, challenge: &[u8]) -> Vec<u8> {
    let digest = hmac_bytes::<md5::Md5>(password.expose().as_bytes(), &[challenge]);
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("{username} {hex}").into_bytes()
}

// ------------------------------------------------------------------------------------------------
// SCRAM (RFC 5802, RFC 7677, Channel Binding RFC 9266)

/// Hash-Funktion von SCRAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScramHash {
    Sha1,
    Sha256,
}

/// Channel Binding des Clients.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChannelBinding {
    /// Client unterstützt kein Channel Binding (`n`).
    Unsupported,
    /// Client könnte, der Server bietet aber kein -PLUS an (`y`).
    SupportedNotUsed,
    /// `p=tls-exporter` mit den exportierten 32 Bytes.
    TlsExporter(Vec<u8>),
}

impl ChannelBinding {
    fn gs2_header(&self) -> &'static str {
        match self {
            ChannelBinding::Unsupported => "n,,",
            ChannelBinding::SupportedNotUsed => "y,,",
            ChannelBinding::TlsExporter(_) => "p=tls-exporter,,",
        }
    }

    fn data(&self) -> &[u8] {
        match self {
            ChannelBinding::TlsExporter(data) => data,
            _ => &[],
        }
    }
}

/// Fehler im SCRAM-Ablauf.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ScramError {
    /// Was fehlt oder nicht passt (deutsch, übersetzt bei der Anzeige).
    #[error("{}", trf(
        "Server-Nachricht ist kein gültiges SCRAM: {detail}",
        &[("detail", &tr(.0))]
    ))]
    Malformed(&'static str),
    #[error("{}", tr("Server-Nonce passt nicht zur Client-Nonce"))]
    NonceMismatch,
    #[error("{}", trf(
        "Iterationszahl {n} liegt außerhalb des erlaubten Bereichs",
        &[("n", .0)]
    ))]
    Iterations(u32),
    #[error("{}", trf("Server meldet Fehler: {error}", &[("error", .0)]))]
    Server(String),
    #[error(
        "{}",
        tr("Server konnte seine Kenntnis des Passworts nicht nachweisen")
    )]
    ServerSignature,
    #[error(
        "{}",
        tr("Passwort oder Benutzername enthält unzulässige Zeichen (SASLprep)")
    )]
    Prep,
    #[error("{}", tr("Ablauf in falscher Reihenfolge"))]
    State,
}

/// Höchste akzeptierte Iterationszahl (Schutz vor absichtlich teuren Anfragen).
const MAX_ITERATIONS: u32 = 1_000_000;

/// SCRAM-Client. Ablauf: [`client_first`](Self::client_first) →
/// [`client_final`](Self::client_final) mit der ersten Server-Nachricht →
/// [`verify_server_final`](Self::verify_server_final).
pub struct ScramClient {
    hash: ScramHash,
    username: String,
    password: Secret,
    client_nonce: String,
    binding: ChannelBinding,
    client_first_bare: String,
    server_signature: Option<Vec<u8>>,
}

impl fmt::Debug for ScramClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScramClient")
            .field("hash", &self.hash)
            .field("binding", &self.binding.gs2_header())
            .finish_non_exhaustive()
    }
}

impl ScramClient {
    /// `client_nonce`: druckbare ASCII-Zeichen ohne Komma (z. B. Base64 von 18 Zufallsbytes).
    pub fn new(
        hash: ScramHash,
        username: &str,
        password: &Secret,
        client_nonce: &str,
        binding: ChannelBinding,
    ) -> Result<Self, ScramError> {
        let prepared_user = stringprep::saslprep(username).map_err(|_| ScramError::Prep)?;
        let prepared_password =
            stringprep::saslprep(password.expose()).map_err(|_| ScramError::Prep)?;
        let escaped = prepared_user.replace('=', "=3D").replace(',', "=2C");
        let client_first_bare = format!("n={escaped},r={client_nonce}");
        Ok(Self {
            hash,
            username: escaped,
            password: Secret::new(prepared_password.into_owned()),
            client_nonce: client_nonce.to_owned(),
            binding,
            client_first_bare,
            server_signature: None,
        })
    }

    /// Erste Client-Nachricht (`gs2-header` + `client-first-message-bare`).
    pub fn client_first(&self) -> String {
        format!("{}{}", self.binding.gs2_header(), self.client_first_bare)
    }

    /// Verarbeitet `server-first-message` und liefert `client-final-message`.
    pub fn client_final(&mut self, server_first: &str) -> Result<String, ScramError> {
        if let Some(e) = server_first.strip_prefix("e=") {
            return Err(ScramError::Server(e.to_owned()));
        }
        let mut nonce = None;
        let mut salt = None;
        let mut iterations = None;
        for (i, part) in server_first.split(',').enumerate() {
            let (key, value) = part
                .split_once('=')
                .ok_or(ScramError::Malformed("Attribut ohne ="))?;
            match (i, key) {
                (0, "m") => return Err(ScramError::Malformed("Pflicht-Erweiterung m")),
                (0, "r") => nonce = Some(value),
                (1, "s") => {
                    salt = Some(
                        B64.decode(value)
                            .map_err(|_| ScramError::Malformed("Salt"))?,
                    );
                }
                (2, "i") => {
                    iterations = Some(
                        value
                            .parse::<u32>()
                            .map_err(|_| ScramError::Malformed("Iterationen"))?,
                    );
                }
                (0..=2, _) => return Err(ScramError::Malformed("Reihenfolge r, s, i")),
                _ => {} // Erweiterungen ignorieren
            }
        }
        let nonce = nonce.ok_or(ScramError::Malformed("r fehlt"))?;
        let salt = salt.ok_or(ScramError::Malformed("s fehlt"))?;
        let iterations = iterations.ok_or(ScramError::Malformed("i fehlt"))?;
        if !nonce.starts_with(&self.client_nonce) || nonce.len() == self.client_nonce.len() {
            return Err(ScramError::NonceMismatch);
        }
        if iterations == 0 || iterations > MAX_ITERATIONS {
            return Err(ScramError::Iterations(iterations));
        }

        let mut cbind_input = self.binding.gs2_header().as_bytes().to_vec();
        cbind_input.extend_from_slice(self.binding.data());
        let without_proof = format!("c={},r={nonce}", B64.encode(&cbind_input));
        let auth_message = format!("{},{server_first},{without_proof}", self.client_first_bare);

        let salted = hi(
            self.hash,
            self.password.expose().as_bytes(),
            &salt,
            iterations,
        );
        let client_key = hmac(self.hash, &salted, &[b"Client Key"]);
        let stored_key = digest(self.hash, &client_key);
        let client_signature = hmac(self.hash, &stored_key, &[auth_message.as_bytes()]);
        let proof: Vec<u8> = client_key
            .iter()
            .zip(&client_signature)
            .map(|(a, b)| a ^ b)
            .collect();
        let server_key = hmac(self.hash, &salted, &[b"Server Key"]);
        self.server_signature = Some(hmac(self.hash, &server_key, &[auth_message.as_bytes()]));
        Ok(format!("{without_proof},p={}", B64.encode(proof)))
    }

    /// Prüft `server-final-message` (`v=…`). Erst danach gilt die Anmeldung als echt.
    pub fn verify_server_final(&self, server_final: &str) -> Result<(), ScramError> {
        if let Some(e) = server_final.strip_prefix("e=") {
            return Err(ScramError::Server(e.to_owned()));
        }
        let expected = self.server_signature.as_ref().ok_or(ScramError::State)?;
        let v = server_final
            .split(',')
            .find_map(|p| p.strip_prefix("v="))
            .ok_or(ScramError::Malformed("v fehlt"))?;
        let got = B64.decode(v).map_err(|_| ScramError::Malformed("v"))?;
        if constant_time_eq(&got, expected) {
            Ok(())
        } else {
            Err(ScramError::ServerSignature)
        }
    }

    /// Benutzername nach SASLprep und Escaping (für Tests und Logs ohne Passwort).
    pub fn escaped_username(&self) -> &str {
        &self.username
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn hmac_bytes<D>(key: &[u8], parts: &[&[u8]]) -> Vec<u8>
where
    D: Digest + BlockSizeUser,
{
    // HMAC akzeptiert Schlüssel jeder Länge; der Fehlerfall tritt nicht ein.
    let mut mac = match <SimpleHmac<D> as KeyInit>::new_from_slice(key) {
        Ok(mac) => mac,
        Err(_) => return Vec::new(),
    };
    for p in parts {
        mac.update(p);
    }
    mac.finalize().into_bytes().to_vec()
}

fn hmac(hash: ScramHash, key: &[u8], parts: &[&[u8]]) -> Vec<u8> {
    match hash {
        ScramHash::Sha1 => hmac_bytes::<sha1::Sha1>(key, parts),
        ScramHash::Sha256 => hmac_bytes::<sha2::Sha256>(key, parts),
    }
}

fn digest(hash: ScramHash, data: &[u8]) -> Vec<u8> {
    match hash {
        ScramHash::Sha1 => sha1::Sha1::digest(data).to_vec(),
        ScramHash::Sha256 => sha2::Sha256::digest(data).to_vec(),
    }
}

fn hi(hash: ScramHash, password: &[u8], salt: &[u8], iterations: u32) -> Vec<u8> {
    match hash {
        ScramHash::Sha1 => {
            let mut out = [0u8; 20];
            pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password, salt, iterations, &mut out);
            out.to_vec()
        }
        ScramHash::Sha256 => {
            let mut out = [0u8; 32];
            pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password, salt, iterations, &mut out);
            out.to_vec()
        }
    }
}

/// Hash zu einem SCRAM-Verfahren.
pub fn scram_hash(mechanism: Mechanism) -> Option<ScramHash> {
    match mechanism {
        Mechanism::ScramSha256 | Mechanism::ScramSha256Plus => Some(ScramHash::Sha256),
        Mechanism::ScramSha1 | Mechanism::ScramSha1Plus => Some(ScramHash::Sha1),
        _ => None,
    }
}

/// `true` für die -PLUS-Varianten.
pub fn uses_channel_binding(mechanism: Mechanism) -> bool {
    mechanism.needs_channel_binding()
}

/// Fehler im SASL-Ablauf.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SaslError {
    #[error("{}", tr("Unerwartete Rückfrage des Servers bei der Anmeldung"))]
    Unexpected,
    #[error("{}", tr("Kein SASL-Verfahren"))]
    NotSasl,
    #[error(transparent)]
    Scram(#[from] ScramError),
}

/// gs2-Kopf: `p` bei -PLUS; `y`, wenn wir binden könnten, der Server -PLUS aber nicht anbietet;
/// sonst `n` (RFC 5802, 6).
pub fn binding_for(mech: Mechanism, offer: &ServerOffer, cb: Option<Vec<u8>>) -> ChannelBinding {
    match cb {
        Some(data) if uses_channel_binding(mech) => ChannelBinding::TlsExporter(data),
        Some(_) => {
            let plus = format!("{}-PLUS", mech.sasl_name());
            if offer.sasl.iter().any(|m| m.eq_ignore_ascii_case(&plus)) {
                ChannelBinding::Unsupported
            } else {
                ChannelBinding::SupportedNotUsed
            }
        }
        None => ChannelBinding::Unsupported,
    }
}

pub fn without_plus(mech: Mechanism) -> Mechanism {
    match mech {
        Mechanism::ScramSha256Plus => Mechanism::ScramSha256,
        Mechanism::ScramSha1Plus => Mechanism::ScramSha1,
        other => other,
    }
}

pub fn is_channel_binding_problem(server_error: &str) -> bool {
    matches!(
        server_error,
        "channel-binding-not-supported"
            | "unsupported-channel-binding-type"
            | "channel-bindings-dont-match"
    )
}

/// Ablauf eines SASL-Verfahrens auf Client-Seite, unabhängig vom Protokoll (IMAP `AUTHENTICATE`,
/// SMTP `AUTH`). Base64 und Leitung macht der Aufrufer.
pub enum SaslExchange {
    Plain {
        response: zeroize::Zeroizing<Vec<u8>>,
        sent: bool,
    },
    Login {
        username: String,
        password: Secret,
        step: u8,
    },
    CramMd5 {
        username: String,
        password: Secret,
        sent: bool,
    },
    Scram {
        client: Box<ScramClient>,
        step: u8,
    },
}

impl SaslExchange {
    /// `nonce`: Client-Nonce für SCRAM (z. B. Base64 von 18 Zufallsbytes).
    pub fn new(
        mech: Mechanism,
        username: &str,
        password: &Secret,
        binding: ChannelBinding,
        nonce: &str,
    ) -> Result<Self, SaslError> {
        Ok(match mech {
            Mechanism::Plain => SaslExchange::Plain {
                response: zeroize::Zeroizing::new(plain_response(username, password)),
                sent: false,
            },
            Mechanism::Login => SaslExchange::Login {
                username: username.to_owned(),
                password: password.clone(),
                step: 0,
            },
            Mechanism::CramMd5 => SaslExchange::CramMd5 {
                username: username.to_owned(),
                password: password.clone(),
                sent: false,
            },
            Mechanism::ImapLogin => {
                return Err(SaslError::NotSasl);
            }
            scram => {
                let hash = scram_hash(scram).ok_or(SaslError::NotSasl)?;
                SaslExchange::Scram {
                    client: Box::new(ScramClient::new(hash, username, password, nonce, binding)?),
                    step: 0,
                }
            }
        })
    }

    /// Erste Nachricht für SASL-IR, falls das Verfahren eine hat.
    pub fn initial(&mut self) -> Result<Option<zeroize::Zeroizing<Vec<u8>>>, SaslError> {
        Ok(match self {
            SaslExchange::Plain { response, sent } => {
                *sent = true;
                Some(response.clone())
            }
            SaslExchange::Scram { client, step } => {
                *step = 1;
                Some(zeroize::Zeroizing::new(client.client_first().into_bytes()))
            }
            _ => None,
        })
    }

    pub fn respond(&mut self, challenge: &[u8]) -> Result<zeroize::Zeroizing<Vec<u8>>, SaslError> {
        let unexpected = || SaslError::Unexpected;
        Ok(zeroize::Zeroizing::new(match self {
            SaslExchange::Plain { response, sent } => {
                if *sent {
                    return Err(unexpected());
                }
                *sent = true;
                response.to_vec()
            }
            SaslExchange::Login {
                username,
                password,
                step,
            } => {
                *step += 1;
                match step {
                    1 => username.as_bytes().to_vec(),
                    2 => password.expose().as_bytes().to_vec(),
                    _ => return Err(unexpected()),
                }
            }
            SaslExchange::CramMd5 {
                username,
                password,
                sent,
            } => {
                if *sent {
                    return Err(unexpected());
                }
                *sent = true;
                cram_md5_response(username, password, challenge)
            }
            SaslExchange::Scram { client, step } => {
                let text = std::str::from_utf8(challenge).map_err(|_| SaslError::Unexpected)?;
                match step {
                    0 => {
                        *step = 1;
                        client.client_first().into_bytes()
                    }
                    1 => {
                        *step = 2;
                        client.client_final(text)?.into_bytes()
                    }
                    2 => {
                        client.verify_server_final(text)?;
                        *step = 3;
                        Vec::new()
                    }
                    _ => return Err(unexpected()),
                }
            }
        }))
    }

    /// Nach `OK`: Bei SCRAM muss der Server sich ausgewiesen haben.
    pub fn finished(&self) -> Result<(), SaslError> {
        match self {
            SaslExchange::Scram { step, .. } if *step != 3 => {
                Err(SaslError::Scram(ScramError::ServerSignature))
            }
            _ => Ok(()),
        }
    }
}

/// SCRAM-Gegenstelle für Testserver (Mock-IMAP/-SMTP). Nie im ausgelieferten Programm.
#[cfg(any(test, feature = "testing"))]
pub struct ScramServer {
    hash: ScramHash,
    username: String,
    password: String,
    salt: Vec<u8>,
    iterations: u32,
    server_nonce: String,
    /// Bietet der Server -PLUS an, und welche Bindungsdaten hat die Verbindung?
    plus_offered: bool,
    cb_data: Option<Vec<u8>>,
    state: Option<(String, String, String, String)>, // gs2, client-first-bare, server-first, nonce
}

#[cfg(any(test, feature = "testing"))]
impl ScramServer {
    pub fn new(
        hash: ScramHash,
        username: &str,
        password: &str,
        plus_offered: bool,
        cb_data: Option<Vec<u8>>,
    ) -> Self {
        Self {
            hash,
            username: username.to_owned(),
            password: password.to_owned(),
            salt: b"franko-test-salt".to_vec(),
            iterations: 4096,
            server_nonce: "srvNonce3rfcNHYJY1ZVvWVs7j".to_owned(),
            plus_offered,
            cb_data,
            state: None,
        }
    }

    /// `client-first` → `server-first`, sonst `Err("e=…")`.
    pub fn server_first(&mut self, client_first: &str) -> Result<String, String> {
        let (gs2, bare) = if let Some(rest) = client_first.strip_prefix("n,,") {
            ("n,,", rest)
        } else if let Some(rest) = client_first.strip_prefix("y,,") {
            if self.plus_offered && self.cb_data.is_some() {
                return Err("e=server-does-support-channel-binding".into());
            }
            ("y,,", rest)
        } else if let Some(rest) = client_first.strip_prefix("p=tls-exporter,,") {
            if !self.plus_offered || self.cb_data.is_none() {
                return Err("e=channel-binding-not-supported".into());
            }
            ("p=tls-exporter,,", rest)
        } else if client_first.starts_with("p=") {
            return Err("e=unsupported-channel-binding-type".into());
        } else {
            return Err("e=other-error".into());
        };
        let mut user = None;
        let mut cnonce = None;
        for part in bare.split(',') {
            if let Some(u) = part.strip_prefix("n=") {
                user = Some(u.replace("=2C", ",").replace("=3D", "="));
            } else if let Some(r) = part.strip_prefix("r=") {
                cnonce = Some(r.to_owned());
            }
        }
        let (Some(user), Some(cnonce)) = (user, cnonce) else {
            return Err("e=other-error".into());
        };
        if user != self.username {
            return Err("e=unknown-user".into());
        }
        let nonce = format!("{cnonce}{}", self.server_nonce);
        let server_first = format!(
            "r={nonce},s={},i={}",
            B64.encode(&self.salt),
            self.iterations
        );
        self.state = Some((gs2.to_owned(), bare.to_owned(), server_first.clone(), nonce));
        Ok(server_first)
    }

    /// `client-final` → `server-final` (`v=…`), sonst `Err("e=…")`.
    pub fn server_final(&mut self, client_final: &str) -> Result<String, String> {
        let Some((gs2, bare, server_first, nonce)) = self.state.take() else {
            return Err("e=other-error".into());
        };
        let Some((without_proof, proof)) = client_final.rsplit_once(",p=") else {
            return Err("e=other-error".into());
        };
        let mut expected_c = gs2.as_bytes().to_vec();
        if gs2.starts_with("p=") {
            expected_c.extend_from_slice(self.cb_data.as_deref().unwrap_or_default());
        }
        if without_proof != format!("c={},r={nonce}", B64.encode(&expected_c)) {
            return Err("e=channel-bindings-dont-match".into());
        }
        let proof = B64
            .decode(proof)
            .map_err(|_| "e=invalid-encoding".to_string())?;
        let auth_message = format!("{bare},{server_first},{without_proof}");
        let salted = hi(
            self.hash,
            self.password.as_bytes(),
            &self.salt,
            self.iterations,
        );
        let client_key = hmac(self.hash, &salted, &[b"Client Key"]);
        let stored_key = digest(self.hash, &client_key);
        let signature = hmac(self.hash, &stored_key, &[auth_message.as_bytes()]);
        let recovered: Vec<u8> = proof.iter().zip(&signature).map(|(a, b)| a ^ b).collect();
        if proof.len() != signature.len()
            || !constant_time_eq(&digest(self.hash, &recovered), &stored_key)
        {
            return Err("e=invalid-proof".into());
        }
        let server_key = hmac(self.hash, &salted, &[b"Server Key"]);
        Ok(format!(
            "v={}",
            B64.encode(hmac(self.hash, &server_key, &[auth_message.as_bytes()]))
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(names: &[&str], login: bool) -> ServerOffer {
        ServerOffer {
            sasl: names.iter().map(|s| s.to_string()).collect(),
            login_command: login,
        }
    }

    const TLS: SelectContext = SelectContext {
        tls: true,
        plaintext_confirmed: false,
        channel_binding: false,
    };

    #[test]
    fn rfc5802_scram_sha1() {
        let mut c = ScramClient::new(
            ScramHash::Sha1,
            "user",
            &Secret::new("pencil"),
            "fyko+d2lbbFgONRv9qkxdawL",
            ChannelBinding::Unsupported,
        )
        .unwrap();
        assert_eq!(c.client_first(), "n,,n=user,r=fyko+d2lbbFgONRv9qkxdawL");
        let fin = c
            .client_final("r=fyko+d2lbbFgONRv9qkxdawL3rfcNHYJY1ZVvWVs7j,s=QSXCR+Q6sek8bf92,i=4096")
            .unwrap();
        assert_eq!(
            fin,
            "c=biws,r=fyko+d2lbbFgONRv9qkxdawL3rfcNHYJY1ZVvWVs7j,p=v0X8v3Bz2T0CJGbJQyF0X+HI4Ts="
        );
        c.verify_server_final("v=rmF9pqV8S7suAoZWja4dJRkFsKQ=")
            .unwrap();
        assert_eq!(
            c.verify_server_final("v=AAAAAAAAAAAAAAAAAAAAAAAAAAA="),
            Err(ScramError::ServerSignature)
        );
    }

    #[test]
    fn rfc7677_scram_sha256() {
        let mut c = ScramClient::new(
            ScramHash::Sha256,
            "user",
            &Secret::new("pencil"),
            "rOprNGfwEbeRWgbNEkqO",
            ChannelBinding::Unsupported,
        )
        .unwrap();
        assert_eq!(c.client_first(), "n,,n=user,r=rOprNGfwEbeRWgbNEkqO");
        let fin = c
            .client_final(
                "r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096",
            )
            .unwrap();
        assert_eq!(
            fin,
            "c=biws,r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,p=dHzbZapWIk4jUhN+Ute9ytag9zjfMHgsqmmiz7AndVQ="
        );
        c.verify_server_final("v=6rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4=")
            .unwrap();
    }

    #[test]
    fn channel_binding_header_and_data() {
        let mut c = ScramClient::new(
            ScramHash::Sha256,
            "user",
            &Secret::new("pencil"),
            "abc",
            ChannelBinding::TlsExporter(vec![1, 2, 3]),
        )
        .unwrap();
        assert_eq!(c.client_first(), "p=tls-exporter,,n=user,r=abc");
        let fin = c
            .client_final("r=abcdef,s=QSXCR+Q6sek8bf92,i=4096")
            .unwrap();
        let expected_c = B64.encode([b"p=tls-exporter,,".as_slice(), &[1, 2, 3]].concat());
        assert!(
            fin.starts_with(&format!("c={expected_c},r=abcdef,p=")),
            "{fin}"
        );

        let y = ScramClient::new(
            ScramHash::Sha256,
            "user",
            &Secret::new("p"),
            "abc",
            ChannelBinding::SupportedNotUsed,
        )
        .unwrap();
        assert!(y.client_first().starts_with("y,,"));
    }

    #[test]
    fn scram_rejects_bad_server_messages() {
        let mk = || {
            ScramClient::new(
                ScramHash::Sha256,
                "user",
                &Secret::new("pencil"),
                "abc",
                ChannelBinding::Unsupported,
            )
            .unwrap()
        };
        assert_eq!(
            mk().client_final("r=xyz123,s=QSXCR+Q6sek8bf92,i=4096"),
            Err(ScramError::NonceMismatch)
        );
        assert_eq!(
            mk().client_final("r=abc,s=QSXCR+Q6sek8bf92,i=4096"),
            Err(ScramError::NonceMismatch)
        );
        assert_eq!(
            mk().client_final("r=abcd,s=QSXCR+Q6sek8bf92,i=0"),
            Err(ScramError::Iterations(0))
        );
        assert_eq!(
            mk().client_final("e=invalid-proof"),
            Err(ScramError::Server("invalid-proof".into()))
        );
        assert!(matches!(
            mk().client_final("m=ext,r=abcd,s=QSXCR+Q6sek8bf92,i=4096"),
            Err(ScramError::Malformed(_))
        ));
        assert_eq!(mk().verify_server_final("v=abc"), Err(ScramError::State));
    }

    #[test]
    fn scram_escapes_username() {
        let c = ScramClient::new(
            ScramHash::Sha256,
            "a,b=c",
            &Secret::new("x"),
            "n",
            ChannelBinding::Unsupported,
        )
        .unwrap();
        assert_eq!(c.escaped_username(), "a=2Cb=3Dc");
        assert_eq!(c.client_first(), "n,,n=a=2Cb=3Dc,r=n");
    }

    #[test]
    fn scram_client_and_test_server_agree() {
        for (cb, plus) in [
            (ChannelBinding::Unsupported, false),
            (ChannelBinding::SupportedNotUsed, false),
            (ChannelBinding::TlsExporter(vec![7; 32]), true),
        ] {
            let mut server =
                ScramServer::new(ScramHash::Sha256, "u", "pw", plus, Some(vec![7; 32]));
            let mut c =
                ScramClient::new(ScramHash::Sha256, "u", &Secret::new("pw"), "cn", cb).unwrap();
            let sf = server.server_first(&c.client_first()).unwrap();
            let cf = c.client_final(&sf).unwrap();
            let fin = server.server_final(&cf).unwrap();
            c.verify_server_final(&fin).unwrap();
        }
        let mut server = ScramServer::new(ScramHash::Sha1, "u", "pw", false, None);
        let mut c = ScramClient::new(
            ScramHash::Sha1,
            "u",
            &Secret::new("falsch"),
            "cn",
            ChannelBinding::Unsupported,
        )
        .unwrap();
        let sf = server.server_first(&c.client_first()).unwrap();
        let cf = c.client_final(&sf).unwrap();
        assert_eq!(server.server_final(&cf), Err("e=invalid-proof".into()));
    }

    #[test]
    fn rfc2195_cram_md5() {
        let r = cram_md5_response(
            "tim",
            &Secret::new("tanstaaftanstaaf"),
            b"<1896.697170952@postoffice.reston.mci.net>",
        );
        assert_eq!(r, b"tim b913a602c7eda7a495b4e6e7334d3890");
    }

    #[test]
    fn plain_layout() {
        assert_eq!(plain_response("u", &Secret::new("p")), b"\0u\0p");
    }

    #[test]
    fn automatic_prefers_scram() {
        let o = offer(&["PLAIN", "LOGIN", "SCRAM-SHA-1", "SCRAM-SHA-256"], true);
        assert_eq!(
            select(&o, AuthMethod::Automatic, TLS),
            Ok(Mechanism::ScramSha256)
        );
        let plus = SelectContext {
            channel_binding: true,
            ..TLS
        };
        let o = offer(&["SCRAM-SHA-256", "SCRAM-SHA-256-PLUS", "PLAIN"], true);
        assert_eq!(
            select(&o, AuthMethod::Automatic, plus),
            Ok(Mechanism::ScramSha256Plus)
        );
        // Ohne Channel Binding wird -PLUS übersprungen.
        assert_eq!(
            select(&o, AuthMethod::Automatic, TLS),
            Ok(Mechanism::ScramSha256)
        );
    }

    #[test]
    fn automatic_falls_back_to_plain_then_login_command() {
        let o = offer(&["PLAIN", "LOGIN"], true);
        assert_eq!(select(&o, AuthMethod::Automatic, TLS), Ok(Mechanism::Plain));
        let o = offer(&[], true);
        assert_eq!(
            select(&o, AuthMethod::Automatic, TLS),
            Ok(Mechanism::ImapLogin)
        );
        let o = offer(&[], false);
        assert_eq!(
            select(&o, AuthMethod::Automatic, TLS),
            Err(SelectError::NothingSuitable)
        );
    }

    #[test]
    fn cram_md5_only_when_chosen() {
        let o = offer(&["CRAM-MD5"], false);
        assert_eq!(
            select(&o, AuthMethod::Automatic, TLS),
            Err(SelectError::NothingSuitable)
        );
        assert_eq!(select(&o, AuthMethod::CramMd5, TLS), Ok(Mechanism::CramMd5));
    }

    #[test]
    fn cleartext_passwords_need_tls_or_confirmation() {
        let o = offer(&["PLAIN", "LOGIN"], true);
        let plain_conn = SelectContext {
            tls: false,
            plaintext_confirmed: false,
            channel_binding: false,
        };
        assert_eq!(
            select(&o, AuthMethod::Automatic, plain_conn),
            Err(SelectError::NothingSuitable)
        );
        assert_eq!(
            select(&o, AuthMethod::Plain, plain_conn),
            Err(SelectError::CleartextRefused(Mechanism::Plain))
        );
        let confirmed = SelectContext {
            plaintext_confirmed: true,
            ..plain_conn
        };
        assert_eq!(
            select(&o, AuthMethod::Automatic, confirmed),
            Ok(Mechanism::Plain)
        );
    }

    #[test]
    fn fixed_choice_must_be_offered() {
        let o = offer(&["PLAIN"], true);
        assert_eq!(
            select(&o, AuthMethod::ScramSha256, TLS),
            Err(SelectError::NotOffered(Mechanism::ScramSha256))
        );
        assert_eq!(
            select(
                &offer(&["SCRAM-SHA-256-PLUS"], false),
                AuthMethod::ScramSha256Plus,
                TLS
            ),
            Err(SelectError::NoChannelBinding(Mechanism::ScramSha256Plus))
        );
    }
}
