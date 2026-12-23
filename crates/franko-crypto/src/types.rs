//! Gemeinsame Typen für die Oberfläche: Verfahren, Schlüssel-Verweise, Schlüsselinfos, Siegel.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Ab so vielen Tagen vor Ablauf warnt Franko („läuft bald ab“).
pub const EXPIRY_WARNING_DAYS: i64 = 30;

/// Verfahren.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Method {
    OpenPgp,
    Smime,
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Method::OpenPgp => "OpenPGP",
            Method::Smime => "S/MIME",
        })
    }
}

/// Verweis auf einen Schlüssel oder ein Zertifikat in der [`crate::KeyStore`].
///
/// OpenPGP: Fingerprint des Primärschlüssels (Hex, Großbuchstaben, 40 Zeichen bei v4).
/// S/MIME: SHA-256 über das DER-kodierte Zertifikat (Hex, Großbuchstaben, 64 Zeichen).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct KeyRef {
    pub method: Method,
    pub fingerprint: String,
}

impl KeyRef {
    pub fn openpgp(fingerprint: impl Into<String>) -> Self {
        Self {
            method: Method::OpenPgp,
            fingerprint: fingerprint.into().to_ascii_uppercase(),
        }
    }

    pub fn smime(fingerprint: impl Into<String>) -> Self {
        Self {
            method: Method::Smime,
            fingerprint: fingerprint.into().to_ascii_uppercase(),
        }
    }

    /// Name für einen Eintrag im Schlüsselbund des Systems, falls die App die Passphrase dort
    /// ablegt (z. B. `franko-crypto:openpgp:3A1F…`). Stabil über Programmversionen.
    pub fn secret_name(&self) -> String {
        let kind = match self.method {
            Method::OpenPgp => "openpgp",
            Method::Smime => "smime",
        };
        format!("franko-crypto:{kind}:{}", self.fingerprint)
    }
}

impl fmt::Display for KeyRef {
    /// Fingerprint in Vierergruppen, wie man ihn vorliest.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&grouped_fingerprint(&self.fingerprint))
    }
}

/// `3A1F0C…` → `3A1F 0C…` (Vierergruppen, wie GnuPG sie zeigt).
pub fn grouped_fingerprint(hex: &str) -> String {
    let mut out = String::with_capacity(hex.len() + hex.len() / 4);
    for (i, c) in hex.chars().enumerate() {
        if i > 0 && i % 4 == 0 {
            out.push(' ');
        }
        out.push(c.to_ascii_uppercase());
    }
    out
}

/// Angaben zu einem X.509-Zertifikat (S/MIME), für den Dialog hinter dem Siegel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CertDetails {
    /// Inhaber im RFC-4514-Format (`CN=…,O=…`).
    pub subject: String,
    /// Aussteller im RFC-4514-Format.
    pub issuer: String,
    /// Seriennummer (Hex).
    pub serial: String,
    /// Gültig ab (Unix-Sekunden).
    pub not_before: i64,
    /// Gültig bis (Unix-Sekunden).
    pub not_after: i64,
    /// Ein CA-Zertifikat (Zwischen- oder Wurzelzertifikat), kein Personenzertifikat.
    pub ca: bool,
    /// Ausdrücklich vom Nutzer als vertrauenswürdig markiert.
    pub trusted: bool,
}

/// Ein Schlüssel oder Zertifikat, wie die Oberfläche es zeigt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyInfo {
    pub key: KeyRef,
    /// OpenPGP: User-IDs (`Name <adresse>`); S/MIME: Common Name des Inhabers.
    pub user_ids: Vec<String>,
    /// Adressen in Kleinbuchstaben (OpenPGP aus den User-IDs, S/MIME aus subjectAltName und
    /// `emailAddress`).
    pub emails: Vec<String>,
    /// z. B. „Ed25519/Cv25519“ oder „RSA 3072“.
    pub algorithm: String,
    /// Erzeugt (OpenPGP) bzw. gültig ab (S/MIME), Unix-Sekunden.
    pub created: i64,
    /// Läuft ab (Unix-Sekunden); `None` = unbegrenzt.
    pub expires: Option<i64>,
    /// Privater Schlüssel liegt in der Ablage (eigener Schlüssel).
    pub has_secret: bool,
    pub can_sign: bool,
    pub can_encrypt: bool,
    /// OpenPGP: widerrufen.
    pub revoked: bool,
    /// S/MIME: Zertifikatsangaben.
    pub cert: Option<CertDetails>,
}

impl KeyInfo {
    /// Abgelaufen zum Zeitpunkt `now` (Unix-Sekunden).
    pub fn expired_at(&self, now: i64) -> bool {
        self.expires.is_some_and(|e| e <= now)
    }

    /// Läuft innerhalb von [`EXPIRY_WARNING_DAYS`] Tagen ab (und ist noch gültig).
    pub fn expires_soon_at(&self, now: i64) -> bool {
        self.expires
            .is_some_and(|e| e > now && e - now <= EXPIRY_WARNING_DAYS * 86_400)
    }

    /// Hat der Schlüssel diese Adresse (ohne Groß-/Kleinschreibung)?
    pub fn has_email(&self, email: &str) -> bool {
        let email = email.trim().to_ascii_lowercase();
        self.emails.contains(&email)
    }
}

/// Ergebnis einer Signaturprüfung – entspricht den Siegeln im Mailkopf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Grün: Signatur gültig, Schlüssel bekannt bzw. Kette vertrauenswürdig.
    Valid,
    /// Gelb: Signatur mathematisch gültig, aber Schlüssel unbekannt, neu, geändert, abgelaufen,
    /// widerrufen oder die Kette endet nicht bei einer vertrauenswürdigen Stelle; Details in
    /// [`Notes`].
    ValidUnknown,
    /// Rot: Signatur ungültig oder Inhalt verändert.
    Invalid,
    /// Nicht prüfbar: der öffentliche Schlüssel des Absenders fehlt (OpenPGP). Die App kann ihn
    /// per WKD suchen und erneut prüfen.
    NoPublicKey,
    /// Nicht prüfbar: Algorithmus oder Format nicht unterstützt.
    Unsupported,
}

/// Farbe des Siegels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seal {
    Green,
    Yellow,
    Red,
}

impl Verdict {
    /// Siegel laut Konzept: grün „Signatur gültig“, gelb „gültig, Schlüssel aber unbekannt oder
    /// neu“ (auch: nicht prüfbar), rot „ungültig oder verändert“.
    pub fn seal(self) -> Seal {
        match self {
            Verdict::Valid => Seal::Green,
            Verdict::ValidUnknown | Verdict::NoPublicKey | Verdict::Unsupported => Seal::Yellow,
            Verdict::Invalid => Seal::Red,
        }
    }
}

/// Hinweise zu einer Signatur (warum gelb, was die Oberfläche zusätzlich sagen sollte).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Notes {
    /// OpenPGP: Schlüssel zum ersten Mal für diese Adresse gesehen (Trust on first use).
    pub first_seen: bool,
    /// OpenPGP: Für diese Adresse war ein anderer Schlüssel bekannt.
    pub key_changed: bool,
    /// OpenPGP: Der Schlüssel ist nur angeboten (kam mit einer Mail), noch nicht übernommen.
    pub not_accepted: bool,
    /// S/MIME: Kette endet nicht bei einer vertrauenswürdigen Stelle.
    pub untrusted_chain: bool,
    /// Schlüssel/Zertifikat abgelaufen.
    pub expired: bool,
    /// Läuft in den nächsten [`EXPIRY_WARNING_DAYS`] Tagen ab.
    pub expires_soon: bool,
    /// Zertifikat noch nicht gültig.
    pub not_yet_valid: bool,
    /// OpenPGP: Schlüssel widerrufen.
    pub revoked: bool,
    /// Die Absenderadresse (`From`) gehört nicht zum Schlüssel bzw. Zertifikat.
    pub sender_mismatch: bool,
    /// Ausdrücklich vom Nutzer bestätigt (Fingerprint verglichen bzw. Zertifikat vertraut).
    pub verified: bool,
}

/// Eine geprüfte Signatur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureReport {
    pub method: Method,
    pub verdict: Verdict,
    pub notes: Notes,
    /// Schlüssel bzw. Zertifikat des Unterzeichners, falls bekannt.
    pub signer: Option<KeyInfo>,
    /// Was die Signatur über den Unterzeichner sagt (OpenPGP: Fingerprint oder Key-ID aus der
    /// Signatur; S/MIME: Fingerprint des Zertifikats) – auch wenn der Schlüssel fehlt.
    pub signer_id: String,
    /// Signaturzeitpunkt laut Signatur (Unix-Sekunden).
    pub signed_at: Option<i64>,
    /// Kurzer technischer Grund bei `Invalid`/`Unsupported` (englisch, ohne Inhalt).
    pub detail: Option<String>,
}
