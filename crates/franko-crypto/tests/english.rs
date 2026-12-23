//! Alle Fehlermeldungen haben einen englischen Katalogeintrag (`i18n/en/m12.txt`). Eigener
//! Testprozess, weil `i18n::set` prozessweit gilt.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use franko_core::i18n::{self, Lang};
use franko_crypto::{CryptoError, KeyRef};

#[test]
fn every_error_is_translated() {
    i18n::set(Lang::En);
    let _ = i18n::missing();
    let all = [
        CryptoError::Malformed("x".into()),
        CryptoError::Unsupported("x".into()),
        CryptoError::TooLarge,
        CryptoError::NoSecretKey,
        CryptoError::Locked(vec![KeyRef::openpgp("AB")]),
        CryptoError::WrongPassphrase,
        CryptoError::EmptyPassphrase,
        CryptoError::Decrypt("x".into()),
        CryptoError::MissingKeys(vec!["a@example.org".into(), "b@example.org".into()]),
        CryptoError::NoOwnKey,
        CryptoError::CannotSign,
        CryptoError::InvalidKey("x".into()),
        CryptoError::KeyNotFound,
        CryptoError::Pkcs12("x".into()),
        CryptoError::Store("x".into()),
        CryptoError::Protect("x".into()),
    ];
    for e in &all {
        let text = e.to_string();
        assert!(
            !text.contains('ü') && !text.contains('ä') && !text.contains("Schlüssel"),
            "{text}"
        );
    }
    assert_eq!(i18n::missing(), Vec::<String>::new());
    assert_eq!(
        CryptoError::MissingKeys(vec!["a@example.org".into()]).to_string(),
        "No key for a@example.org"
    );
    assert_eq!(
        CryptoError::WrongPassphrase.to_string(),
        "The passphrase is wrong"
    );
}
