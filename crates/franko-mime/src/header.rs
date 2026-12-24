//! Kopfzeilen: RFC-2047-Wörter dekodieren, Adressen anzeigen.

use mail_parser::HeaderForm;

/// Dekodiert einen rohen Kopfzeilen-Text (RFC 2047, auch UTF-8 nach RFC 6532) und faltet
/// Zeilenumbrüche zu Leerzeichen.
pub fn decode_text(raw: &str) -> String {
    decode_bytes(raw.as_bytes())
}

/// Wie [`decode_text`], für Bytes in beliebiger Kodierung (ungültiges UTF-8 wird ersetzt).
pub fn decode_bytes(raw: &[u8]) -> String {
    let parsed = HeaderForm::Text.parse(raw);
    match parsed.value().as_text() {
        Some(text) => single_line(text),
        None => single_line(String::from_utf8_lossy(raw).trim()),
    }
}

/// Macht aus Zeilenumbrüchen und anderen Steuerzeichen Leerzeichen. Kodierte Wörter dürfen
/// solche Zeichen enthalten (`=0D=0A`), eine Kopfzeile bleibt trotzdem einzeilig.
pub(crate) fn single_line(text: &str) -> String {
    let breaks = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
    if !text.contains(breaks) {
        return text.to_owned();
    }
    text.split(|c| c == ' ' || breaks(c))
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Betreff ohne „Re:“, „AW:“, „Fwd:“ und ähnliche Präfixe (für Sortierung und Threads).
pub fn base_subject(subject: &str) -> &str {
    mail_parser::thread_name(subject)
}

/// Faltet Text für Vergleiche: Unicode-Kompatibilitätszerlegung (NFKD), ohne diakritische
/// Zeichen, klein geschrieben, „ß“ als „ss“. „Ärger“ und „arger“ werden gleich.
pub fn fold(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization as _;
    use unicode_normalization::char::is_combining_mark;
    text.nfkd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .fold(String::new(), |mut out, c| {
            if c == 'ß' {
                out.push_str("ss");
            } else {
                out.push(c);
            }
            out
        })
}

/// Absender oder Empfänger.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Mailbox {
    pub name: Option<String>,
    pub email: Option<String>,
}

impl Mailbox {
    pub fn new(name: Option<&str>, email: Option<&str>) -> Self {
        let clean = |s: Option<&str>| s.map(|s| single_line(s.trim())).filter(|s| !s.is_empty());
        Self {
            name: clean(name),
            email: clean(email),
        }
    }

    /// Kurzform für die Liste: Name, sonst Adresse.
    pub fn short(&self) -> &str {
        self.name
            .as_deref()
            .or(self.email.as_deref())
            .unwrap_or_default()
    }

    /// „Name <adresse>“ oder nur die Adresse.
    pub fn full(&self) -> String {
        match (&self.name, &self.email) {
            (Some(n), Some(e)) if n != e => format!("{n} <{e}>"),
            (Some(n), _) => n.clone(),
            (None, Some(e)) => e.clone(),
            (None, None) => String::new(),
        }
    }
}

/// Mehrere Adressen, mit Komma getrennt.
pub fn join_full(list: &[Mailbox]) -> String {
    list.iter()
        .map(Mailbox::full)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Mehrere Adressen in Kurzform.
pub fn join_short(list: &[Mailbox]) -> String {
    list.iter()
        .map(Mailbox::short)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoded_words_are_decoded() {
        assert_eq!(
            decode_text("=?ISO-8859-1?Q?Gr=FC=DFe?= aus K=F6ln"),
            "Grüße aus K=F6ln"
        );
        assert_eq!(
            decode_text("=?UTF-8?B?w4RyZ2VyIG1pdA==?= =?UTF-8?Q?_=C3=9Cmlauten?="),
            "Ärger mit Ümlauten"
        );
        assert_eq!(
            decode_text("Grüße direkt in UTF-8"),
            "Grüße direkt in UTF-8"
        );
        assert_eq!(decode_text("  gefaltet\r\n weiter "), "gefaltet weiter");
    }

    /// Google Play schickt Betreffs, deren kodierter Text mit einem Umbruch beginnt.
    #[test]
    fn encoded_line_breaks_become_spaces() {
        assert_eq!(
            decode_text(
                "=?UTF-8?Q?=0D=0ADein_Abo_f=C3=BCr_Fu=C3=9Fball_wird_v?=\r\n =?UTF-8?Q?erl=C3=A4ngert?="
            ),
            "Dein Abo für Fußball wird verlängert"
        );
        assert_eq!(decode_text("=?UTF-8?Q?Eins=0D=0A=09Zwei=0A?="), "Eins Zwei");
        assert_eq!(decode_text("=?UTF-8?Q?=0D=0A?="), "");
        let m = Mailbox::new(Some("\r\nAnna\nBeispiel"), Some("anna@example.org"));
        assert_eq!(m.short(), "Anna Beispiel");
    }

    #[test]
    fn broken_encoded_words_stay_readable() {
        assert_eq!(decode_text("=?UTF-8?B?kaputt"), "=?UTF-8?B?kaputt");
        assert_eq!(decode_bytes(b"\xff Text"), "\u{fffd} Text");
    }

    #[test]
    fn base_subject_drops_reply_prefixes() {
        assert_eq!(base_subject("Re: AW: Fwd: Termin"), "Termin");
        assert_eq!(base_subject("WG: Termin"), "Termin");
        assert_eq!(base_subject("Termin"), "Termin");
    }

    #[test]
    fn fold_ignores_case_and_accents() {
        assert_eq!(fold("Ärger Über Öl"), "arger uber ol");
        assert_eq!(fold("Straße"), "strasse");
        assert_eq!(fold("Ｆｕｌｌ ﬁ"), "full fi");
        assert_eq!(fold("Café"), fold("CAFE\u{301}"));
    }

    #[test]
    fn mailbox_display() {
        let m = Mailbox::new(Some(" Anna "), Some("anna@example.org"));
        assert_eq!(m.short(), "Anna");
        assert_eq!(m.full(), "Anna <anna@example.org>");
        let bare = Mailbox::new(Some(""), Some("bob@example.org"));
        assert_eq!(bare.short(), "bob@example.org");
        assert_eq!(
            join_full(&[m, bare]),
            "Anna <anna@example.org>, bob@example.org"
        );
    }
}
