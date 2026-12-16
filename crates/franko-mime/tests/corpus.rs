//! Korpus-Test (M04): alle Mails in `tests/fixtures/mails/` parsen ohne Panik; Betreff, Absender,
//! Text und Anhänge stimmen mit `<name>.toml` überein.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use franko_mime::{Line, join_full, parse};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expected {
    subject: Option<String>,
    from: Option<String>,
    #[serde(default)]
    text_contains: Vec<String>,
    #[serde(default)]
    html_contains: Vec<String>,
    lines: Option<Vec<(u8, String)>>,
    attachments: Vec<String>,
    binary_attachment: Option<String>,
    #[serde(default)]
    embedded_subjects: Vec<String>,
    embedded_text: Option<String>,
}

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/mails")
}

/// Inhalt des Binäranhangs, wie ihn `generate.py` schreibt.
fn binary_payload() -> Vec<u8> {
    let mut v: Vec<u8> = (0..=255u8).collect::<Vec<_>>().repeat(40);
    v.extend_from_slice(b"\x00\r\n\r\n.\r\nEnde");
    v
}

#[test]
fn every_fixture_matches_its_expectation() {
    let mut checked = 0;
    let mut entries: Vec<PathBuf> = std::fs::read_dir(corpus_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "eml"))
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let raw = std::fs::read(&path).unwrap();
        let expected: Expected =
            toml::from_str(&std::fs::read_to_string(path.with_extension("toml")).unwrap())
                .unwrap_or_else(|e| panic!("{name}.toml: {e}"));
        let mail = parse(&raw);

        assert_eq!(mail.subject, expected.subject, "{name}: Betreff");
        if let Some(from) = &expected.from {
            assert_eq!(&join_full(&mail.from), from, "{name}: Absender");
        }
        let text = mail
            .text
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        for needle in &expected.text_contains {
            assert!(
                text.contains(needle),
                "{name}: Text ohne {needle:?}:\n{text}"
            );
        }
        for needle in &expected.html_contains {
            let html = mail.html.as_deref().unwrap_or_default();
            assert!(html.contains(needle), "{name}: HTML ohne {needle:?}");
        }
        if let Some(lines) = &expected.lines {
            let want: Vec<Line> = lines.iter().map(|(d, t)| Line::new(*d, t)).collect();
            assert_eq!(mail.text, want, "{name}: Zeilen");
        }
        let names: Vec<&str> = mail.attachments.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, expected.attachments, "{name}: Anhänge");
        if let Some(bin) = &expected.binary_attachment {
            let a = mail.attachments.iter().find(|a| &a.name == bin).unwrap();
            assert_eq!(a.data, binary_payload(), "{name}: Anhang byte-genau");
        }
        let embedded: Vec<&str> = mail
            .embedded
            .iter()
            .map(|e| e.mail.subject.as_deref().unwrap_or_default())
            .collect();
        assert_eq!(embedded, expected.embedded_subjects, "{name}: eingebettet");
        if let Some(t) = &expected.embedded_text {
            let inner = &mail.embedded[0].mail.text;
            assert!(inner.iter().any(|l| &l.text == t), "{name}: {inner:?}");
        }
        checked += 1;
    }
    assert!(checked >= 16, "nur {checked} Fixtures gefunden");
}

/// Robustheit: jedes Präfix jeder Fixture parst ohne Panik (abgeschnittene Mails).
#[test]
fn truncated_fixtures_do_not_panic() {
    for entry in std::fs::read_dir(corpus_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "eml") {
            continue;
        }
        let raw = std::fs::read(&path).unwrap();
        for cut in (0..raw.len()).step_by(7) {
            let _ = parse(&raw[..cut]);
        }
    }
}
