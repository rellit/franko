//! Identitäten eines Kontos bearbeiten (M11): Name, Adresse, Antwort an, Signaturen, Zitat-
//! Position, Sprache der Rechtschreibprüfung. Entfernen ohne Rückfrage, mit Rückgängig.

use franko_core::account::{AccountId, Identity};
use iced::Task;

use super::{Franko, Message};

#[derive(Debug, Clone)]
pub enum IdentityMsg {
    Add(AccountId),
    Remove(AccountId, usize),
    Restore,
    Name(AccountId, usize, String),
    Address(AccountId, usize, String),
    ReplyTo(AccountId, usize, String),
    SignatureNew(AccountId, usize, Option<String>),
    SignatureReply(AccountId, usize, Option<String>),
    ReplyBelow(AccountId, usize, bool),
    Language(AccountId, usize, Option<String>),
    /// Verfahren für Signieren und Verschlüsseln (M12).
    Crypto(AccountId, usize, franko_core::account::CryptoMethod),
    /// Neue Mails standardmäßig signieren.
    Sign(AccountId, usize, bool),
    /// Den eigenen OpenPGP-Schlüssel mitschicken und Verschlüsseln (ADR 0023).
    OpenPgp(AccountId, usize, PgpOption, bool),
}

/// Schalter für den eigenen OpenPGP-Schlüssel an einer Identität (ADR 0023).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PgpOption {
    /// **Meinen Schlüssel mitschicken (Autocrypt)**
    Autocrypt,
    /// **Verschlüsselung bevorzugen**
    PreferEncrypt,
    /// **Verschlüsseln, wenn möglich**
    EncryptWhenPossible,
    /// **Öffentlichen Schlüssel anhängen**
    AttachKey,
}

impl Franko {
    fn identity_mut(&mut self, account: &AccountId, n: usize) -> Option<&mut Identity> {
        self.settings
            .accounts
            .iter_mut()
            .find(|a| &a.id == account)
            .and_then(|a| a.identities.get_mut(n))
    }

    pub fn identities_update(&mut self, m: IdentityMsg) -> Task<Message> {
        match m {
            IdentityMsg::Add(account) => {
                if let Some(a) = self.settings.accounts.iter_mut().find(|a| a.id == account) {
                    // Name und Signaturen der ersten Identität als Vorlage.
                    let template = a.identities.first().cloned().unwrap_or_default();
                    a.identities.push(Identity {
                        address: String::new(),
                        reply_to: None,
                        ..template
                    });
                }
            }
            IdentityMsg::Remove(account, n) => {
                if let Some(a) = self.settings.accounts.iter_mut().find(|a| a.id == account)
                    && a.identities.len() > 1
                    && n < a.identities.len()
                {
                    let removed = a.identities.remove(n);
                    self.identity_removed = Some((account, n, removed));
                }
            }
            IdentityMsg::Restore => {
                if let Some((account, n, identity)) = self.identity_removed.take()
                    && let Some(a) = self.settings.accounts.iter_mut().find(|a| a.id == account)
                {
                    let at = n.min(a.identities.len());
                    a.identities.insert(at, identity);
                }
            }
            IdentityMsg::Name(a, n, v) => {
                if let Some(i) = self.identity_mut(&a, n) {
                    i.name = v;
                }
            }
            IdentityMsg::Address(a, n, v) => {
                if let Some(i) = self.identity_mut(&a, n) {
                    i.address = v.trim().to_owned();
                }
            }
            IdentityMsg::ReplyTo(a, n, v) => {
                if let Some(i) = self.identity_mut(&a, n) {
                    let v = v.trim();
                    i.reply_to = (!v.is_empty()).then(|| v.to_owned());
                }
            }
            IdentityMsg::SignatureNew(a, n, v) => {
                if let Some(i) = self.identity_mut(&a, n) {
                    i.signature_new = v;
                }
            }
            IdentityMsg::SignatureReply(a, n, v) => {
                if let Some(i) = self.identity_mut(&a, n) {
                    i.signature_reply = v;
                }
            }
            IdentityMsg::ReplyBelow(a, n, v) => {
                if let Some(i) = self.identity_mut(&a, n) {
                    i.reply_below = v;
                }
            }
            IdentityMsg::Language(a, n, v) => {
                if let Some(i) = self.identity_mut(&a, n) {
                    i.spell_language = v;
                }
            }
            IdentityMsg::Crypto(a, n, v) => {
                if let Some(i) = self.identity_mut(&a, n) {
                    i.crypto = v;
                }
            }
            IdentityMsg::Sign(a, n, v) => {
                if let Some(i) = self.identity_mut(&a, n) {
                    i.sign = v;
                }
            }
            IdentityMsg::OpenPgp(a, n, option, v) => {
                if let Some(i) = self.identity_mut(&a, n) {
                    match option {
                        PgpOption::Autocrypt => i.autocrypt = v,
                        PgpOption::PreferEncrypt => i.prefer_encrypt = v,
                        PgpOption::EncryptWhenPossible => i.encrypt_when_possible = v,
                        PgpOption::AttachKey => i.attach_key = v,
                    }
                }
            }
        }
        self.save_settings();
        Task::none()
    }
}
