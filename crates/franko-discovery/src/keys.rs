//! OpenPGP-Schlüssel in Verzeichnissen suchen (ADR 0023 §4).
//!
//! **Nach Adresse**, in dieser Reihenfolge, der erste Treffer gewinnt:
//! 1. Web Key Directory, erst die erweiterte Methode (`openpgpkey.<domain>`), dann die direkte,
//! 2. DANE: `OPENPGPKEY`-Eintrag im DNS, nur mit geprüftem DNSSEC (sonst übersprungen),
//! 3. keys.openpgp.org (`/vks/v1/by-email/`),
//! 4. keys.mailvelope.com (`/api/v1/key?email=`).
//!
//! **Nach Fingerabdruck:** keys.openpgp.org (`/vks/v1/by-fingerprint/`), dann ein HKP-Server
//! (`/pks/lookup?op=get`). Den HKP-Server fragt Franko nie nach einer Adresse.
//!
//! Ein Treffer zählt nur, wenn er einen Schlüssel mit User-ID für die Adresse bzw. genau diesen
//! Fingerabdruck enthält; was damit geschieht (angenommen, angeboten), entscheidet die
//! Schlüsselablage. Gefragt werden nur die gewählten Verzeichnisse. Abrufe gehen über den Client
//! aus `franko-net` (ohne Cookies, Referrer und User-Agent, mit Zeit- und Größengrenze), DNS über
//! `hickory-resolver` mit DNSSEC-Prüfung; `franko-crypto` bleibt ohne Netz.

use std::future::Future;

use franko_core::settings::KeyDirectory;
use sha2::Digest as _;

use crate::urlencode;

/// Ein `OPENPGPKEY`-Eintrag aus dem DNS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsKey {
    pub data: Vec<u8>,
    /// DNSSEC-Kette bis zur Wurzel geprüft.
    pub secure: bool,
}

/// Netzzugang der Schlüsselsuche. Jede Methode hält ihr Zeitlimit ein und liefert bei Fehlern
/// „nichts“.
pub trait KeyNet: Sync {
    /// HTTP(S)-GET, Inhalt roh.
    fn fetch(&self, url: &str) -> impl Future<Output = Option<Vec<u8>>> + Send;
    /// `OPENPGPKEY`-Einträge eines Namens.
    fn openpgpkey(&self, name: &str) -> impl Future<Output = Vec<DnsKey>> + Send;
}

/// Wo die Verzeichnisse liegen. Tests lenken alles auf einen lokalen Server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    /// Statt `https://` vor WKD-Adressen (Tests: `http://127.0.0.1:<port>/`).
    pub wkd_base: Option<String>,
    pub keys_openpgp_org: String,
    pub mailvelope: String,
    pub hkp: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            wkd_base: None,
            keys_openpgp_org: "https://keys.openpgp.org".into(),
            mailvelope: "https://keys.mailvelope.com".into(),
            hkp: "https://keyserver.ubuntu.com".into(),
        }
    }
}

impl Endpoints {
    /// Alles unter einer Adresse (Tests): `<base>/<host>/…` für WKD, `<base>/vks`, `<base>/mv`,
    /// `<base>/hkp`.
    pub fn local(base: &str) -> Self {
        let base = base.trim_end_matches('/');
        Self {
            wkd_base: Some(format!("{base}/")),
            keys_openpgp_org: format!("{base}/vks"),
            mailvelope: format!("{base}/mv"),
            hkp: format!("{base}/hkp"),
        }
    }

    pub(crate) fn wkd(&self, url: String) -> String {
        match (&self.wkd_base, url.strip_prefix("https://")) {
            (Some(base), Some(rest)) => format!("{base}{rest}"),
            _ => url,
        }
    }
}

/// Ein Treffer: woher und die Daten, wie geliefert (armored oder binär).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub directory: KeyDirectory,
    pub data: Vec<u8>,
}

/// DNS-Name des `OPENPGPKEY`-Eintrags (RFC 7929): SHA-256 des lokalen Teils (klein, wie bei
/// WKD), auf 28 Bytes gekürzt, hexadezimal, dann `._openpgpkey.<domain>`. `None` für Adressen
/// ohne ASCII-Domain.
pub fn dane_name(email: &str) -> Option<String> {
    let (local, domain) = email.trim().rsplit_once('@')?;
    let domain = domain.trim_end_matches('.').to_ascii_lowercase();
    if local.is_empty() || domain.is_empty() || !domain.is_ascii() || domain.contains(['/', ' ']) {
        return None;
    }
    let digest = sha2::Sha256::digest(local.to_ascii_lowercase().as_bytes());
    let hex: String = digest.iter().take(28).map(|b| format!("{b:02x}")).collect();
    Some(format!("{hex}._openpgpkey.{domain}."))
}

fn hex_fingerprint(fingerprint: &str) -> Option<String> {
    let fpr: String = fingerprint
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    (matches!(fpr.len(), 40 | 64) && fpr.chars().all(|c| c.is_ascii_hexdigit())).then_some(fpr)
}

/// `publicKeyArmored` aus der Antwort von keys.mailvelope.com.
fn mailvelope_key(body: &[u8]) -> Option<Vec<u8>> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let armored = value.get("publicKeyArmored")?.as_str()?;
    Some(armored.as_bytes().to_vec())
}

/// Sucht einen Schlüssel für `email` in den gewählten Verzeichnissen.
pub async fn by_address<N: KeyNet>(
    net: &N,
    endpoints: &Endpoints,
    email: &str,
    directories: &[KeyDirectory],
) -> Option<Hit> {
    let email = email.trim().to_ascii_lowercase();
    if !email.contains('@') {
        return None;
    }
    let found = |data: &[u8]| franko_crypto::has_key_for(data, &email);
    for directory in KeyDirectory::ALL {
        if !directories.contains(&directory) || !directory.by_address() {
            continue;
        }
        let data = match directory {
            KeyDirectory::Wkd => {
                let Ok(urls) = franko_crypto::wkd_urls(&email) else {
                    continue;
                };
                let mut hit = None;
                for url in [urls.advanced, urls.direct] {
                    if let Some(d) = net.fetch(&endpoints.wkd(url)).await
                        && found(&d)
                    {
                        hit = Some(d);
                        break;
                    }
                }
                hit
            }
            KeyDirectory::Dane => {
                let Some(name) = dane_name(&email) else {
                    continue;
                };
                net.openpgpkey(&name)
                    .await
                    .into_iter()
                    .find(|k| k.secure && found(&k.data))
                    .map(|k| k.data)
            }
            KeyDirectory::KeysOpenpgpOrg => net
                .fetch(&format!(
                    "{}/vks/v1/by-email/{}",
                    endpoints.keys_openpgp_org,
                    urlencode(&email)
                ))
                .await
                .filter(|d| found(d)),
            KeyDirectory::Mailvelope => net
                .fetch(&format!(
                    "{}/api/v1/key?email={}",
                    endpoints.mailvelope,
                    urlencode(&email)
                ))
                .await
                .and_then(|body| mailvelope_key(&body))
                .filter(|d| found(d)),
            KeyDirectory::Hkp => None,
        };
        if let Some(data) = data {
            return Some(Hit { directory, data });
        }
    }
    None
}

/// Sucht den Schlüssel mit diesem Fingerabdruck (keys.openpgp.org, dann HKP, soweit gewählt).
pub async fn by_fingerprint<N: KeyNet>(
    net: &N,
    endpoints: &Endpoints,
    fingerprint: &str,
    directories: &[KeyDirectory],
) -> Option<Hit> {
    let fpr = hex_fingerprint(fingerprint)?;
    for directory in KeyDirectory::ALL {
        if !directories.contains(&directory) || !directory.by_fingerprint() {
            continue;
        }
        let url = match directory {
            KeyDirectory::KeysOpenpgpOrg => {
                format!("{}/vks/v1/by-fingerprint/{fpr}", endpoints.keys_openpgp_org)
            }
            KeyDirectory::Hkp => format!(
                "{}/pks/lookup?op=get&options=mr&search=0x{fpr}",
                endpoints.hkp
            ),
            _ => continue,
        };
        if let Some(data) = net.fetch(&url).await
            && franko_crypto::has_fingerprint(&data, &fpr)
        {
            return Some(Hit { directory, data });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    fn fixture(name: &str) -> Vec<u8> {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/crypto");
        std::fs::read(dir.join(name)).unwrap()
    }

    const ED: &str = "ed@example.org";

    #[derive(Default)]
    struct FakeNet {
        pages: HashMap<String, Vec<u8>>,
        dns: HashMap<String, Vec<DnsKey>>,
        asked: Mutex<Vec<String>>,
    }

    impl KeyNet for FakeNet {
        async fn fetch(&self, url: &str) -> Option<Vec<u8>> {
            self.asked.lock().unwrap().push(url.to_owned());
            self.pages.get(url).cloned()
        }
        async fn openpgpkey(&self, name: &str) -> Vec<DnsKey> {
            self.asked.lock().unwrap().push(format!("dns:{name}"));
            self.dns.get(name).cloned().unwrap_or_default()
        }
    }

    impl FakeNet {
        fn asked(&self) -> Vec<String> {
            self.asked.lock().unwrap().clone()
        }
    }

    fn run<T>(f: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(f)
    }

    fn urls() -> (String, String, String, String, String) {
        let wkd = franko_crypto::wkd_urls(ED).unwrap();
        (
            wkd.advanced,
            wkd.direct,
            format!("dns:{}", dane_name(ED).unwrap()),
            "https://keys.openpgp.org/vks/v1/by-email/ed%40example.org".into(),
            "https://keys.mailvelope.com/api/v1/key?email=ed%40example.org".into(),
        )
    }

    #[test]
    fn order_first_hit_wins_and_only_chosen_directories_are_asked() {
        let key = fixture("pgp-ed.pub.asc");
        let (advanced, direct, dane, vks, mv) = urls();
        let all = KeyDirectory::ALL;

        // Nichts gefunden: alle gewählten Verzeichnisse in der Reihenfolge, HKP nie nach Adresse.
        let net = FakeNet::default();
        assert_eq!(run(by_address(&net, &Endpoints::default(), ED, &all)), None);
        assert_eq!(
            net.asked(),
            [
                advanced.as_str(),
                direct.as_str(),
                dane.as_str(),
                vks.as_str(),
                mv.as_str()
            ]
        );

        // Treffer bei keys.openpgp.org: Mailvelope wird nicht mehr gefragt.
        let mut net = FakeNet::default();
        net.pages.insert(vks.clone(), key.clone());
        net.pages.insert(mv.clone(), b"{}".to_vec());
        let hit = run(by_address(&net, &Endpoints::default(), ED, &all)).unwrap();
        assert_eq!(hit.directory, KeyDirectory::KeysOpenpgpOrg);
        assert_eq!(
            net.asked(),
            [
                advanced.as_str(),
                direct.as_str(),
                dane.as_str(),
                vks.as_str()
            ]
        );

        // Erweiterte WKD-Methode zuerst.
        let mut net = FakeNet::default();
        net.pages.insert(advanced.clone(), key.clone());
        net.pages.insert(vks.clone(), key.clone());
        let hit = run(by_address(&net, &Endpoints::default(), ED, &all)).unwrap();
        assert_eq!(hit.directory, KeyDirectory::Wkd);
        assert_eq!(net.asked(), [advanced.as_str()]);

        // Direkte Methode, wenn die erweiterte nichts (Taugliches) liefert.
        let mut net = FakeNet::default();
        net.pages
            .insert(advanced.clone(), b"<html>404</html>".to_vec());
        net.pages.insert(direct.clone(), key.clone());
        let hit = run(by_address(&net, &Endpoints::default(), ED, &all)).unwrap();
        assert_eq!((hit.directory, hit.data), (KeyDirectory::Wkd, key.clone()));
        assert_eq!(net.asked(), [advanced.as_str(), direct.as_str()]);

        // Abgeschaltete Verzeichnisse werden nicht gefragt.
        let net = FakeNet::default();
        let only = [KeyDirectory::Mailvelope, KeyDirectory::Dane];
        assert_eq!(
            run(by_address(&net, &Endpoints::default(), ED, &only)),
            None
        );
        assert_eq!(
            net.asked(),
            [dane.as_str(), mv.as_str()],
            "Reihenfolge fest, nicht die der Liste"
        );

        // Mailvelope liefert JSON mit dem Schlüssel.
        let mut net = FakeNet::default();
        let json =
            serde_json::json!({ "publicKeyArmored": String::from_utf8(key.clone()).unwrap() });
        net.pages.insert(mv.clone(), json.to_string().into_bytes());
        let hit = run(by_address(&net, &Endpoints::default(), ED, &all)).unwrap();
        assert_eq!(
            (hit.directory, hit.data),
            (KeyDirectory::Mailvelope, key.clone())
        );
    }

    #[test]
    fn a_hit_needs_a_key_for_that_address() {
        let (_, _, _, vks, mv) = urls();
        let mut net = FakeNet::default();
        // Schlüssel einer anderen Adresse zählt nicht – weiter zum nächsten Verzeichnis.
        net.pages.insert(vks, fixture("pgp-rsa.pub.asc"));
        let json = serde_json::json!({ "publicKeyArmored": String::from_utf8(fixture("pgp-ed.pub.asc")).unwrap() });
        net.pages.insert(mv, json.to_string().into_bytes());
        let hit = run(by_address(
            &net,
            &Endpoints::default(),
            ED,
            &KeyDirectory::ALL,
        ))
        .unwrap();
        assert_eq!(hit.directory, KeyDirectory::Mailvelope);
    }

    #[test]
    fn dane_without_valid_dnssec_is_ignored() {
        let key = fixture("pgp-ed.pub.gpg");
        let (_, _, dane, vks, _) = urls();
        let name = dane.trim_start_matches("dns:").to_owned();
        let dirs = [KeyDirectory::Dane, KeyDirectory::KeysOpenpgpOrg];

        let mut net = FakeNet::default();
        net.dns.insert(
            name.clone(),
            vec![DnsKey {
                data: key.clone(),
                secure: false,
            }],
        );
        assert_eq!(
            run(by_address(&net, &Endpoints::default(), ED, &dirs)),
            None
        );
        assert_eq!(
            net.asked(),
            [dane.as_str(), vks.as_str()],
            "ungeprüft: weiter zum nächsten"
        );

        let mut net = FakeNet::default();
        net.dns.insert(
            name,
            vec![DnsKey {
                data: key.clone(),
                secure: true,
            }],
        );
        let hit = run(by_address(&net, &Endpoints::default(), ED, &dirs)).unwrap();
        assert_eq!((hit.directory, hit.data), (KeyDirectory::Dane, key));
    }

    #[test]
    fn by_fingerprint_only_vks_and_hkp_and_only_the_exact_key() {
        let key = fixture("pgp-ed.pub.asc");
        let fpr = {
            let dir = std::env::temp_dir().join(format!("franko-keys-fpr-{}", std::process::id()));
            let mut store =
                franko_crypto::KeyStore::open_with(&dir, franko_crypto::KdfStrength::Weak).unwrap();
            let f = store.import_openpgp(&key).unwrap()[0]
                .key
                .fingerprint
                .clone();
            let _ = std::fs::remove_dir_all(&dir);
            f
        };
        let vks = format!("https://keys.openpgp.org/vks/v1/by-fingerprint/{fpr}");
        let hkp =
            format!("https://keyserver.ubuntu.com/pks/lookup?op=get&options=mr&search=0x{fpr}");

        // Falscher Schlüssel bei keys.openpgp.org: verworfen, HKP gefragt.
        let mut net = FakeNet::default();
        net.pages.insert(vks.clone(), fixture("pgp-rsa.pub.asc"));
        net.pages.insert(hkp.clone(), key.clone());
        let spaced = fpr.to_ascii_lowercase();
        let hit = run(by_fingerprint(
            &net,
            &Endpoints::default(),
            &spaced,
            &KeyDirectory::ALL,
        ))
        .unwrap();
        assert_eq!(hit.directory, KeyDirectory::Hkp);
        assert_eq!(
            net.asked(),
            [vks.as_str(), hkp.as_str()],
            "WKD, DANE, Mailvelope nie nach Fingerabdruck"
        );

        // HKP abgeschaltet: nur keys.openpgp.org.
        let net = FakeNet::default();
        let dirs = [KeyDirectory::Wkd, KeyDirectory::KeysOpenpgpOrg];
        assert_eq!(
            run(by_fingerprint(&net, &Endpoints::default(), &fpr, &dirs)),
            None
        );
        assert_eq!(net.asked(), [vks.as_str()]);

        // Unsinn als Fingerabdruck: niemand wird gefragt.
        let net = FakeNet::default();
        assert_eq!(
            run(by_fingerprint(
                &net,
                &Endpoints::default(),
                "1234",
                &KeyDirectory::ALL
            )),
            None
        );
        assert!(net.asked().is_empty());
    }

    #[test]
    fn dane_names_and_local_endpoints() {
        // RFC 7929, Anhang A: hugh@example.com
        assert_eq!(
            dane_name("hugh@example.com").unwrap(),
            "c93f1e400f26708f98cb19d936620da35eec8f72e57f9eec01c1afd6._openpgpkey.example.com."
        );
        assert_eq!(dane_name("Hugh@EXAMPLE.com"), dane_name("hugh@example.com"));
        assert_eq!(dane_name("kein-at"), None);
        assert_eq!(dane_name("x@bücher.example"), None);

        let e = Endpoints::local("http://127.0.0.1:8080/");
        assert_eq!(
            e.wkd("https://openpgpkey.example.org/.well-known/x".into()),
            "http://127.0.0.1:8080/openpgpkey.example.org/.well-known/x"
        );
        assert_eq!(e.keys_openpgp_org, "http://127.0.0.1:8080/vks");
        assert_eq!(
            Endpoints::default().wkd("https://a/b".into()),
            "https://a/b"
        );
    }
}
