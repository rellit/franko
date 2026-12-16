//! Welche Wörter eines Mailtexts geprüft werden (M11).
//!
//! Ausgenommen sind Zitate (`>`-Zeilen), die Signatur (ab `-- `), Code (Markdown-Blöcke mit ```
//! oder `~~~` und `Inline-Code`), URLs, Mailadressen und Wörter mit Ziffern. Bindestriche und
//! Apostrophe gehören zum Wort („E-Mail“, „geht's“), am Rand nicht.

use std::ops::Range;

/// Byte-Bereiche der Wörter, die geprüft werden sollen.
pub fn words(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut fence: Option<&str> = None;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let body = line.trim_end_matches(['\n', '\r']);
        let trimmed = body.trim_start();
        if let Some(f) = fence {
            if trimmed.starts_with(f) {
                fence = None;
            }
            continue;
        }
        if trimmed.starts_with("```") {
            fence = Some("```");
            continue;
        }
        if trimmed.starts_with("~~~") {
            fence = Some("~~~");
            continue;
        }
        if body == "-- " || body == "--" {
            // Signatur: der Rest bleibt ungeprüft.
            break;
        }
        if trimmed.starts_with('>') {
            continue;
        }
        line_words(body, start, &mut out);
    }
    out
}

fn line_words(line: &str, base: usize, out: &mut Vec<Range<usize>>) {
    // Inline-Code ausklammern.
    let mut code = Vec::new();
    let mut open: Option<usize> = None;
    for (i, c) in line.char_indices() {
        if c == '`' {
            match open.take() {
                Some(s) => code.push(s..i + 1),
                None => open = Some(i),
            }
        }
    }
    // Tokens: alles zwischen Leerraum.
    let mut i = 0;
    let bytes = line.len();
    while i < bytes {
        let rest = &line[i..];
        let Some(first) = rest.chars().next() else {
            break;
        };
        if first.is_whitespace() {
            i += first.len_utf8();
            continue;
        }
        let len = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let token = i..i + len;
        i += len;
        if code
            .iter()
            .any(|c| c.start < token.end && token.start < c.end)
        {
            continue;
        }
        let t = &line[token.clone()];
        if is_url(t) || t.contains('@') {
            continue;
        }
        split_token(line, token, base, out);
    }
}

fn is_url(t: &str) -> bool {
    let t = t.trim_start_matches(['(', '<', '[', '"', '„', '“']);
    t.contains("://") || t.starts_with("www.") || t.starts_with("mailto:")
}

/// Zerlegt ein Token an Satzzeichen in Wörter; Bindestrich und Apostroph innen bleiben.
fn split_token(line: &str, token: Range<usize>, base: usize, out: &mut Vec<Range<usize>>) {
    let t = &line[token.clone()];
    let mut start: Option<usize> = None;
    let chars: Vec<(usize, char)> = t.char_indices().collect();
    let inner = |k: usize| -> bool {
        // Bindestrich/Apostroph zählt, wenn links und rechts ein Buchstabe steht.
        k > 0
            && k + 1 < chars.len()
            && chars[k - 1].1.is_alphabetic()
            && chars[k + 1].1.is_alphabetic()
    };
    let mut push = |s: usize, e: usize| {
        let w = &t[s..e];
        if w.chars().count() >= 2 && !w.chars().any(|c| c.is_ascii_digit()) {
            out.push(base + token.start + s..base + token.start + e);
        }
    };
    for (k, &(idx, c)) in chars.iter().enumerate() {
        let part = c.is_alphanumeric() || (matches!(c, '-' | '\'' | '’') && inner(k));
        match (part, start) {
            (true, None) => start = Some(idx),
            (false, Some(s)) => {
                push(s, idx);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        push(s, t.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(text: &str) -> Vec<&str> {
        words(text).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn plain_words_with_punctuation() {
        assert_eq!(
            list("Hallo Welt, wie geht's? Die E-Mail kam (gestern)."),
            [
                "Hallo", "Welt", "wie", "geht's", "Die", "E-Mail", "kam", "gestern"
            ]
        );
    }

    #[test]
    fn quotes_signature_and_code_stay_unchecked() {
        let text = "Danke Feher!\n> Zitat mit Feher\n  > auch eingerückt\n```\nlet feher = 1;\n```\nText mit `inline feher` Code.\n-- \nSignatur Feher\n";
        assert_eq!(list(text), ["Danke", "Feher", "Text", "mit", "Code"]);
    }

    #[test]
    fn urls_addresses_and_numbers_are_skipped() {
        assert_eq!(
            list(
                "Siehe https://example.org/feher und www.feher.de, schreib an tim@example.org oder <mailto:a@b>. Termin 10Uhr in B2."
            ),
            ["Siehe", "und", "schreib", "an", "oder", "Termin", "in"]
        );
    }

    #[test]
    fn hyphens_and_apostrophes_only_inside_words() {
        assert_eq!(
            list("-Anfang Ende- 'zitiert' Rock’n’Roll"),
            ["Anfang", "Ende", "zitiert", "Rock’n’Roll"]
        );
    }

    #[test]
    fn ranges_point_into_the_text() {
        let text = "Grüße\naus Köln";
        let r = words(text);
        assert_eq!(&text[r[0].clone()], "Grüße");
        assert_eq!(&text[r[2].clone()], "Köln");
    }

    #[test]
    fn tilde_fences() {
        assert_eq!(list("~~~\nfeher\n~~~\nwieder da"), ["wieder", "da"]);
    }
}
