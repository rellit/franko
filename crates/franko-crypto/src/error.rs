//! Fehler der Krypto-Schicht. Die Texte sieht der Nutzer (Siegel, Hinweise beim Entschlüsseln,
//! Einstellungsseite *Schlüssel & Zertifikate*), deshalb laufen sie über `tr`/`trf`. Technische
//! Details aus den Bibliotheken bleiben englisch und enthalten nie Klartext oder Schlüssel.

use franko_core::i18n::{tr, trf};

use crate::types::KeyRef;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CryptoError {
    /// Die Struktur ist kaputt (MIME, CMS/ASN.1, OpenPGP-Pakete).
    #[error("{}", trf("Die geschützte Nachricht ist beschädigt: {error}", &[("error", .0)]))]
    Malformed(String),
    /// Verfahren, Algorithmus oder Format, das Franko nicht kann.
    #[error("{}", trf("Nicht unterstützt: {what}", &[("what", .0)]))]
    Unsupported(String),
    /// OpenPGP-Nachricht mit bzip2-Kompression (ADR 0009: ohne das Feature `bzip2`).
    #[error(
        "{}",
        tr("Die Nachricht ist mit bzip2 komprimiert; das unterstützt Franko nicht")
    )]
    Bzip2,
    /// Die Nachricht ist an keinen eigenen Schlüssel verschlüsselt.
    #[error(
        "{}",
        tr("Für diese Nachricht gibt es keinen passenden privaten Schlüssel")
    )]
    NoSecretKey,
    /// Ein passender eigener Schlüssel liegt vor, ist aber nicht entsperrt. Die Liste nennt die
    /// Schlüssel, für die die Passphrase gebraucht wird.
    #[error(
        "{}",
        tr("Der private Schlüssel ist gesperrt – bitte die Passphrase eingeben")
    )]
    Locked(Vec<KeyRef>),
    #[error("{}", tr("Die Passphrase ist falsch"))]
    WrongPassphrase,
    #[error("{}", tr("Die Passphrase darf nicht leer sein"))]
    EmptyPassphrase,
    /// Entschlüsseln scheiterte trotz passendem Schlüssel (Inhalt verändert, Integritätsprüfung).
    #[error("{}", trf("Entschlüsseln fehlgeschlagen: {error}", &[("error", .0)]))]
    Decrypt(String),
    /// Für diese Empfänger fehlt ein Schlüssel oder Zertifikat zum Verschlüsseln.
    #[error("{}", trf("Kein Schlüssel für {addresses}", &[("addresses", &.0.join(", "))]))]
    MissingKeys(Vec<String>),
    /// Verschlüsseln ohne eigenen Schlüssel: Die Kopie in „Gesendet“ wäre nicht lesbar.
    #[error(
        "{}",
        tr("Kein eigener Schlüssel zum Verschlüsseln – die Kopie in Gesendet wäre nicht lesbar")
    )]
    NoOwnKey,
    /// Der Schlüssel taugt nicht zum Signieren (Verwendungszweck, Algorithmus, abgelaufen).
    #[error("{}", tr("Mit diesem Schlüssel lässt sich nicht signieren"))]
    CannotSign,
    #[error("{}", trf("Ungültiger Schlüssel: {error}", &[("error", .0)]))]
    InvalidKey(String),
    #[error("{}", tr("Schlüssel nicht gefunden"))]
    KeyNotFound,
    #[error("{}", trf("PKCS#12-Datei nicht lesbar: {error}", &[("error", .0)]))]
    Pkcs12(String),
    /// Lesen oder Schreiben der Schlüsselablage.
    #[error("{}", trf("Schlüsselablage: {error}", &[("error", .0)]))]
    Store(String),
    /// Signieren oder Verschlüsseln beim Versand.
    #[error("{}", trf("Signieren oder Verschlüsseln fehlgeschlagen: {error}", &[("error", .0)]))]
    Protect(String),
}

impl CryptoError {
    pub(crate) fn malformed(e: impl std::fmt::Display) -> Self {
        Self::Malformed(e.to_string())
    }

    pub(crate) fn store(e: impl std::fmt::Display) -> Self {
        Self::Store(e.to_string())
    }

    pub(crate) fn protect(e: impl std::fmt::Display) -> Self {
        Self::Protect(e.to_string())
    }

    pub(crate) fn invalid_key(e: impl std::fmt::Display) -> Self {
        Self::InvalidKey(e.to_string())
    }
}

pub type Result<T, E = CryptoError> = std::result::Result<T, E>;
