//! `mailto:`-Links (RFC 6068): Empfänger, Betreff und Text für eine neue Mail.
//!
//! Der Link kommt von fremden Webseiten. Franko übernimmt nur, was man im Fenster sieht und
//! ändern kann (An, Cc, Bcc, Betreff, Text), und verschickt nie von selbst. Andere Felder –
//! vor allem Anhänge – bleiben unbeachtet, Steuerzeichen fallen weg.

/// Längster angenommener Link; echte sind weit kürzer.
pub const MAX_LEN: usize = 64 * 1024;

/// Angaben aus einem `mailto:`-Link.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mailto {
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub body: String,
}

/// Beginnt der Text mit `mailto:` (Groß- und Kleinschreibung egal)?
pub fn is_mailto(url: &str) -> bool {
    url.get(..7)
        .is_some_and(|s| s.eq_ignore_ascii_case("mailto:"))
}

impl Mailto {
    /// `None`, wenn es kein `mailto:`-Link ist oder er unsinnig lang ist.
    pub fn parse(url: &str) -> Option<Self> {
        if !is_mailto(url) || url.len() > MAX_LEN {
            return None;
        }
        let rest = &url[7..];
        // Ein `#fragment` gehört nicht zur Adresse.
        let rest = rest.split('#').next().unwrap_or_default();
        let (to, query) = rest.split_once('?').unwrap_or((rest, ""));
        let mut out = Self {
            to: addresses(to),
            ..Self::default()
        };
        // `&amp;`: schlecht kopierte Links aus HTML-Quelltext.
        for field in query.replace("&amp;", "&").split('&') {
            let (name, value) = field.split_once('=').unwrap_or((field, ""));
            match decode(name).to_ascii_lowercase().as_str() {
                "to" => out.to.extend(addresses(value)),
                "cc" => out.cc.extend(addresses(value)),
                "bcc" => out.bcc.extend(addresses(value)),
                "subject" => out.subject = one_line(&decode(value)),
                "body" => {
                    if !out.body.is_empty() {
                        out.body.push('\n');
                    }
                    out.body.push_str(&lines(&decode(value)));
                }
                _ => {}
            }
        }
        Some(out)
    }
}

/// Adressen, durch (unkodierte) Kommas getrennt.
fn addresses(list: &str) -> Vec<String> {
    list.split(',')
        .map(|a| one_line(&decode(a)))
        .filter(|a| !a.is_empty())
        .collect()
}

/// `%XX` auflösen; ungültige Folgen bleiben stehen. Ein `+` ist ein Plus (RFC 6068, 5).
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let hex = |b: Option<&u8>| b.and_then(|b| char::from(*b).to_digit(16));
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let (Some(high), Some(low)) = (hex(bytes.get(i + 1)), hex(bytes.get(i + 2)))
        {
            out.push((high * 16 + low) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Ohne Zeilenumbrüche und andere Steuerzeichen: Ein Link darf keine Kopfzeilen einschleusen.
fn one_line(text: &str) -> String {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text mit einheitlichen Zeilenenden, ohne andere Steuerzeichen als den Tabulator.
fn lines(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn addresses_subject_and_text() {
        let m = Mailto::parse(
            "MAILTO:anna@example.org,Bob%20%3Cbob+x@example.org%3E?cc=c@example.org&to=d@example.org\
             &Subject=Gr%C3%BC%C3%9Fe%20%26%20mehr&body=Hallo%0D%0A%0D%0AText&bcc=e@example.org",
        )
        .unwrap();
        assert_eq!(
            m.to,
            [
                "anna@example.org",
                "Bob <bob+x@example.org>",
                "d@example.org"
            ]
        );
        assert_eq!(m.cc, ["c@example.org"]);
        assert_eq!(m.bcc, ["e@example.org"]);
        assert_eq!(m.subject, "Grüße & mehr");
        assert_eq!(m.body, "Hallo\n\nText");
        assert_eq!(Mailto::parse("mailto:").unwrap(), Mailto::default());
        assert_eq!(Mailto::parse("mailto:?subject=x").unwrap().subject, "x");
        assert_eq!(
            Mailto::parse("mailto:a@b.de?subject=x&amp;body=y")
                .unwrap()
                .body,
            "y"
        );
    }

    #[test]
    fn hostile_links_change_nothing_but_the_visible_fields() {
        let m = Mailto::parse(
            "mailto:a@example.org%0D%0ABcc:x@example.org?subject=Hi%0ABcc:%20y@example.org\
             &attach=/etc/passwd&attachment=C:%5Cgeheim&from=chef@example.org&body=%00a%1Bb",
        )
        .unwrap();
        assert_eq!(m.to, ["a@example.org Bcc:x@example.org"]);
        assert_eq!(m.subject, "Hi Bcc: y@example.org");
        assert!(m.bcc.is_empty());
        assert_eq!(m.body, "ab");
        assert!(Mailto::parse("https://example.org").is_none());
        assert!(Mailto::parse("mailtö:x").is_none());
        assert!(Mailto::parse(&format!("mailto:{}", "a".repeat(MAX_LEN))).is_none());
        // Kaputte Kodierung bleibt lesbar.
        assert_eq!(Mailto::parse("mailto:a%@b%zz").unwrap().to, ["a%@b%zz"]);
    }
}
