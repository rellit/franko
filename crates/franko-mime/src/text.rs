//! Textkörper für die Anzeige: Zeilen mit Zitatebene, `format=flowed` (RFC 3676) und Links.

use std::ops::Range;

/// Eine Anzeigezeile mit Zitatebene (0 = kein Zitat). Bei `format=flowed` ist eine Zeile ein
/// ganzer Absatz, den die Oberfläche selbst umbricht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub depth: u8,
    pub text: String,
}

impl Line {
    pub fn new(depth: u8, text: impl Into<String>) -> Self {
        Self {
            depth,
            text: text.into(),
        }
    }
}

/// Zerlegt Text in Zeilen; erwartet einen mit [`normalized`] vereinheitlichten Text.
fn raw_lines(text: &str) -> impl Iterator<Item = &str> {
    text.strip_suffix('\n').unwrap_or(text).split('\n')
}

/// Zeilen eines gewöhnlichen Textkörpers. Zitatebene = Zahl der führenden `>`; Leerzeichen
/// dazwischen („> > Text“) sind erlaubt, ein Leerzeichen nach dem letzten `>` fällt weg.
pub fn quoted_lines(text: &str) -> Vec<Line> {
    let text = normalized(text);
    raw_lines(&text)
        .map(|line| {
            let (depth, rest) = quote_prefix(line, true);
            Line::new(depth, rest.strip_prefix(' ').unwrap_or(rest))
        })
        .collect()
}

/// Dekodiert `format=flowed` (RFC 3676): Zeilen mit Leerzeichen am Ende gehen in der nächsten
/// Zeile derselben Zitatebene weiter. Bei `delsp=yes` fällt dieses Leerzeichen weg. Die
/// Signaturtrennung `-- ` fließt nie.
pub fn unflow(text: &str, delsp: bool) -> Vec<Line> {
    let text = normalized(text);
    let mut out: Vec<Line> = Vec::new();
    // Liegt die letzte Ausgabezeile noch „offen“ (die Zeile davor floss)?
    let mut open = false;
    for line in raw_lines(&text) {
        let (depth, rest) = quote_prefix(line, false);
        // Space-Stuffing (RFC 3676, 4.4) rückgängig machen.
        let rest = rest.strip_prefix(' ').unwrap_or(rest);
        let flows = rest.ends_with(' ') && rest != "-- ";
        let piece = if flows && delsp {
            &rest[..rest.len() - 1]
        } else {
            rest
        };
        match out.last_mut() {
            // Fortsetzung nur in derselben Zitatebene (sonst „falsch geflossen“, 4.5).
            Some(last) if open && last.depth == depth => last.text.push_str(piece),
            _ => out.push(Line::new(depth, piece)),
        }
        open = flows;
    }
    out
}

/// Vereinheitlicht Zeilenenden, damit ein fehlender Umbruch am Ende nicht stört.
fn normalized(text: &str) -> String {
    let mut s = text.replace("\r\n", "\n").replace('\r', "\n");
    if !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

/// Zählt führende `>`. `loose`: Leerzeichen zwischen den Zeichen sind erlaubt.
fn quote_prefix(line: &str, loose: bool) -> (u8, &str) {
    let mut depth: u8 = 0;
    let mut rest = line;
    loop {
        if let Some(r) = rest.strip_prefix('>') {
            depth = depth.saturating_add(1);
            rest = r;
            continue;
        }
        if loose
            && depth > 0
            && let Some(r) = rest.strip_prefix(' ')
            && r.starts_with('>')
        {
            rest = r;
            continue;
        }
        break;
    }
    (depth, rest)
}

/// Ein Stück einer Zeile: Text oder Link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment<'a> {
    pub text: &'a str,
    /// Ziel des Links (bei `www.` mit `https://` davor).
    pub link: Option<String>,
}

/// Zerlegt eine Zeile in Text und Links.
pub fn segments(line: &str) -> Vec<Segment<'_>> {
    let mut out = Vec::new();
    let mut pos = 0;
    for range in find_links(line) {
        if range.start > pos {
            out.push(Segment {
                text: &line[pos..range.start],
                link: None,
            });
        }
        let text = &line[range.clone()];
        let target = if text.starts_with("www.") {
            format!("https://{text}")
        } else {
            text.to_owned()
        };
        out.push(Segment {
            text,
            link: Some(target),
        });
        pos = range.end;
    }
    if pos < line.len() || out.is_empty() {
        out.push(Segment {
            text: &line[pos..],
            link: None,
        });
    }
    out
}

const SCHEMES: [&str; 4] = ["https://", "http://", "mailto:", "www."];

/// Findet Links (`http://`, `https://`, `mailto:`, `www.`) als Byte-Bereiche. Satzzeichen am
/// Ende gehören nicht dazu, schließende Klammern nur, wenn der Link eine öffnende enthält.
pub fn find_links(text: &str) -> Vec<Range<usize>> {
    let lower = text.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut from = 0;
    while from < text.len() {
        let Some((start, scheme)) = SCHEMES
            .iter()
            .filter_map(|s| lower[from..].find(s).map(|i| (from + i, *s)))
            .min_by_key(|(i, _)| *i)
        else {
            break;
        };
        // Nur am Wortanfang (nicht „xwww.“ oder mitten in einer Adresse).
        let boundary = text[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !(c.is_alphanumeric() || c == '.' || c == '@' || c == '/'));
        let mut end = start
            + text[start..]
                .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '`'))
                .unwrap_or(text.len() - start);
        // Satzzeichen am Ende abschneiden; Klammern nur, wenn sie nicht zum Link gehören.
        loop {
            let tail = text[start..end].chars().next_back();
            match tail {
                Some('.' | ',' | ';' | ':' | '!' | '?' | '\'' | ']' | '}') => end -= 1,
                Some(')') if text[start..end].matches('(').count()
                    < text[start..end].matches(')').count() =>
                {
                    end -= 1;
                }
                _ => break,
            }
        }
        if boundary && end > start + scheme.len() {
            out.push(start..end);
        }
        from = end.max(start + scheme.len());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(depth: u8, text: &str) -> Line {
        Line::new(depth, text)
    }

    #[test]
    fn plain_quotes_count_levels_with_spaces() {
        let lines = quoted_lines("Hallo\r\n> eins\r\n> > zwei\r\n>>> drei\r\n>kein Leer\r\n");
        assert_eq!(
            lines,
            vec![
                l(0, "Hallo"),
                l(1, "eins"),
                l(2, "zwei"),
                l(3, "drei"),
                l(1, "kein Leer")
            ]
        );
    }

    #[test]
    fn text_without_final_newline_keeps_last_line() {
        assert_eq!(quoted_lines("a\nb"), vec![l(0, "a"), l(0, "b")]);
        assert_eq!(quoted_lines(""), vec![l(0, "")]);
    }

    #[test]
    fn flowed_joins_soft_breaks() {
        let text = "Das ist ein langer \r\nAbsatz, der \r\nweiterläuft.\r\nNeue Zeile.\r\n";
        assert_eq!(
            unflow(text, false),
            vec![
                l(0, "Das ist ein langer Absatz, der weiterläuft."),
                l(0, "Neue Zeile.")
            ]
        );
    }

    #[test]
    fn flowed_delsp_removes_the_space() {
        let text = "Donau\r\ndampf \r\nschiff\r\n";
        assert_eq!(
            unflow(text, true),
            vec![l(0, "Donau"), l(0, "dampfschiff")]
        );
    }

    #[test]
    fn flowed_respects_quote_depth_and_stuffing() {
        let text = concat!(
            ">> alt \r\n",
            ">> weiter\r\n",
            "> mittel \r\n",
            ">neu\r\n",
            "  Leerzeichen-gestopft\r\n",
            " >Kein Zitat\r\n",
            "-- \r\n",
            "Signatur\r\n"
        );
        assert_eq!(
            unflow(text, false),
            vec![
                l(2, "alt weiter"),
                l(1, "mittel neu"),
                l(0, " Leerzeichen-gestopft"),
                l(0, ">Kein Zitat"),
                l(0, "-- "),
                l(0, "Signatur"),
            ]
        );
    }

    #[test]
    fn flowed_does_not_cross_depth_changes() {
        assert_eq!(
            unflow("> zitat \r\nantwort\r\n", false),
            vec![l(1, "zitat "), l(0, "antwort")]
        );
    }

    #[test]
    fn links_are_found_and_trimmed() {
        let t = "Siehe https://example.org/a?b=1. Oder (www.example.org/x), mailto:a@b.de!";
        let found: Vec<&str> = find_links(t).into_iter().map(|r| &t[r]).collect();
        assert_eq!(
            found,
            vec![
                "https://example.org/a?b=1",
                "www.example.org/x",
                "mailto:a@b.de"
            ]
        );
    }

    #[test]
    fn links_keep_balanced_parentheses_and_skip_embedded() {
        let t = "<https://de.wikipedia.org/wiki/Rust_(Programmiersprache)> xwww.nein.de";
        let found: Vec<&str> = find_links(t).into_iter().map(|r| &t[r]).collect();
        assert_eq!(
            found,
            vec!["https://de.wikipedia.org/wiki/Rust_(Programmiersprache)"]
        );
        assert!(find_links("http://").is_empty());
    }

    #[test]
    fn segments_alternate_text_and_links() {
        let s = segments("Gehe zu www.example.org jetzt");
        assert_eq!(s.len(), 3);
        assert_eq!(s[1].text, "www.example.org");
        assert_eq!(s[1].link.as_deref(), Some("https://www.example.org"));
        assert_eq!(s[2].text, " jetzt");
        assert_eq!(segments("").len(), 1);
    }
}
