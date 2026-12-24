//! Hinweis auf neue Versionen (M15): Beim Start fragt Franko einmal die GitHub-Releases ab, wenn
//! „Nach Updates suchen“ an ist. Es lädt nichts herunter und installiert nichts; der Hinweis in
//! der Statusleiste öffnet die Release-Seite im Browser.

use std::path::Path;
use std::time::Duration;

/// Neuestes veröffentlichtes Release (ohne Entwürfe und Vorabversionen).
pub const LATEST_URL: &str = "https://api.github.com/repos/rellit/franko/releases/latest";
/// Nur Seiten unter dieser Adresse öffnet der Hinweis.
const RELEASE_PAGES: &str = "https://github.com/rellit/franko/releases/";
/// Erst nach dem Start, damit die Abfrage das erste Bild nicht bremst.
const DELAY: Duration = Duration::from_secs(5);

/// Eine neuere Version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Ohne führendes `v`, z. B. `1.0.1`.
    pub version: String,
    /// Release-Seite auf GitHub.
    pub url: String,
}

/// Kam dieses Franko als deb oder rpm? Nur diese Pakete legen `share/franko/package-format` neben
/// `bin/` ab (packaging/linux/nfpm.yaml); Updates bringt dann die Paketverwaltung.
pub fn from_package_manager(exe: &Path) -> bool {
    let Some(prefix) = exe.parent().and_then(Path::parent) else {
        return false;
    };
    std::fs::read_to_string(prefix.join("share/franko/package-format"))
        .is_ok_and(|format| matches!(format.trim(), "deb" | "rpm"))
}

/// `x.y.z` als Zahlen; Vorabversionen (`1.0.0-rc.1`) und Fremdes ergeben `None`.
fn parse_version(v: &str) -> Option<(u64, u64, u64)> {
    let mut parts = v.trim().trim_start_matches('v').split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some((major, minor, patch))
}

/// Ist `candidate` neuer als `current`? Unlesbare Versionen sind es nie.
pub fn newer(current: &str, candidate: &str) -> bool {
    // Eigene Vorabversion (`1.0.0-dev`): zählt wie die Version davor.
    let current = current.split(['-', '+']).next().unwrap_or(current);
    match (parse_version(current), parse_version(candidate)) {
        (Some(a), Some(b)) => b > a,
        _ => false,
    }
}

/// Antwort von `releases/latest` lesen: nur Tags `v<x.y.z>`, nur Seiten von Franko.
pub fn parse_latest(json: &[u8]) -> Option<Release> {
    let value: serde_json::Value = serde_json::from_slice(json).ok()?;
    if value.get("draft").and_then(|d| d.as_bool()) == Some(true)
        || value.get("prerelease").and_then(|d| d.as_bool()) == Some(true)
    {
        return None;
    }
    let tag = value.get("tag_name")?.as_str()?;
    let version = tag.strip_prefix('v')?;
    parse_version(version)?;
    let url = value.get("html_url")?.as_str()?;
    url.starts_with(RELEASE_PAGES).then(|| Release {
        version: version.to_owned(),
        url: url.to_owned(),
    })
}

/// Fragt GitHub nach dem neuesten Release; `Some`, wenn es neuer ist als `current`. Fehler
/// (offline, Zeitüberschreitung, Rate-Limit) bleiben still – es ist nur ein Hinweis.
pub async fn check(current: &'static str) -> Option<Release> {
    tokio::time::sleep(DELAY).await;
    let fetcher = franko_net::http::Fetcher::api(Duration::from_secs(10))
        .inspect_err(|e| tracing::debug!(error = %e, "Update-Prüfung: kein HTTP-Client"))
        .ok()?;
    let body = fetcher
        .get_with_agent(LATEST_URL, concat!("franko/", env!("CARGO_PKG_VERSION")))
        .await
        .inspect_err(|e| tracing::debug!(error = %e, "Update-Prüfung fehlgeschlagen"))
        .ok()?;
    let release = parse_latest(&body)?;
    newer(current, &release.version).then_some(release)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn recognises_deb_and_rpm_by_their_marker() {
        let prefix = std::env::temp_dir().join(format!("franko-package-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&prefix);
        let exe = prefix.join("bin/franko");
        let marker = prefix.join("share/franko/package-format");
        assert!(!from_package_manager(&exe), "Tarball, AUR, AppImage");
        std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
        for (content, expected) in [("deb\n", true), ("rpm", true), ("", false), ("zip", false)] {
            std::fs::write(&marker, content).unwrap();
            assert_eq!(from_package_manager(&exe), expected, "{content:?}");
        }
        std::fs::remove_dir_all(&prefix).unwrap();
        assert!(!from_package_manager(Path::new("franko")));
    }

    #[test]
    fn compares_versions() {
        assert!(newer("0.1.0", "1.0.0"));
        assert!(newer("1.0.0", "1.0.1"));
        assert!(newer("1.9.0", "1.10.0"));
        assert!(!newer("1.0.0", "1.0.0"));
        assert!(!newer("1.1.0", "1.0.9"));
        assert!(newer("1.0.0-dev", "1.0.1"));
        assert!(
            !newer("1.0.0-dev", "1.0.0"),
            "eigene Vorabversion zählt wie 1.0.0"
        );
        assert!(!newer("1.0.0", "1.1.0-rc.1"), "Vorabversionen nie");
        assert!(!newer("1.0.0", "franko-M14-layout"));
    }

    #[test]
    fn reads_only_franko_release_tags() {
        let json = br#"{"tag_name":"v1.2.0","html_url":"https://github.com/rellit/franko/releases/tag/v1.2.0","draft":false,"prerelease":false}"#;
        assert_eq!(
            parse_latest(json),
            Some(Release {
                version: "1.2.0".into(),
                url: "https://github.com/rellit/franko/releases/tag/v1.2.0".into()
            })
        );
        // Meilenstein-Tags, fremde Seiten, Vorabversionen und Unsinn: kein Hinweis.
        for bad in [
            br#"{"tag_name":"franko-M14-layout","html_url":"https://github.com/rellit/franko/releases/tag/franko-M14-layout"}"#.as_slice(),
            br#"{"tag_name":"v1.2.0","html_url":"https://example.org/franko"}"#,
            br#"{"tag_name":"v1.2.0","html_url":"https://github.com/rellit/franko/releases/tag/v1.2.0","prerelease":true}"#,
            br#"{"tag_name":"v1.2","html_url":"https://github.com/rellit/franko/releases/tag/v1.2"}"#,
            b"<html>",
        ] {
            assert_eq!(parse_latest(bad), None, "{}", String::from_utf8_lossy(bad));
        }
    }
}
