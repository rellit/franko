//! Signaturen (M11, Konzept „Signaturen“): eine zentrale, benannte Liste; jede Identität wählt
//! eine für neue Mails und eine für Antworten/Weiterleitungen (beide dürfen „keine“ sein).
//!
//! Im Verfassen-Fenster steht die Signatur als Block im Text. Wechselt die Identität, tauscht
//! [`swap`] den Block aus – aber nur, solange er unverändert im Text steht. Wer ihn von Hand
//! geändert hat, behält seine Fassung.

use serde::{Deserialize, Serialize};

/// Trennzeile nach RFC 3676 (Strich, Strich, Leerzeichen).
pub const SEPARATOR: &str = "-- ";

/// Eine benannte Signatur.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Signature {
    /// Feste Kennung, auf die Identitäten verweisen.
    pub id: String,
    /// Name in der Auswahl („Privat“, „Büro kurz“).
    pub name: String,
    /// Inhalt als Text: bei formatierten Signaturen mit `html` die Textfassung, bei älteren
    /// formatierten (0.9) Markdown.
    pub text: String,
    /// Formatiert statt nur Text.
    pub formatted: bool,
    /// Formatierte Signatur als HTML von Franko (M16, ADR 0021). Bilder verweisen mit
    /// `cid:<Datei>` auf Dateien im Ordner `signatures` neben den Einstellungen. Leer bei reinen
    /// Text-Signaturen und bei Markdown aus 0.9.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub html: String,
}

/// Einstellungsseite „Signaturen“: die Liste und die Trennzeile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Signatures {
    /// Trennzeile `-- ` vor die Signatur setzen.
    pub separator: bool,
    #[serde(rename = "signature", skip_serializing_if = "Vec::is_empty")]
    pub list: Vec<Signature>,
}

impl Default for Signatures {
    fn default() -> Self {
        Self {
            separator: true,
            list: Vec::new(),
        }
    }
}

impl Signatures {
    /// Block der Signatur `id`, wie er in den Text kommt.
    pub fn block(&self, id: Option<&str>) -> Option<String> {
        block(find(&self.list, id)?, self.separator)
    }
}

/// Wofür die Signatur gilt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    New,
    Reply,
}

/// Die Signatur mit der Kennung `id`.
pub fn find<'a>(list: &'a [Signature], id: Option<&str>) -> Option<&'a Signature> {
    let id = id?;
    list.iter().find(|s| s.id == id)
}

/// Text des Blocks, wie er im Editor steht: mit Trennzeile, wenn gewünscht. Leere Signaturen
/// ergeben keinen Block.
pub fn block(signature: &Signature, separator: bool) -> Option<String> {
    let text = signature.text.trim_end_matches(['\n', '\r', ' ']);
    if text.trim().is_empty() {
        return None;
    }
    Some(if separator {
        format!("{SEPARATOR}\n{text}")
    } else {
        text.to_owned()
    })
}

/// Setzt den Block in einen neuen Text: hinter den eigenen Text, vor ein Zitat darunter.
///
/// - Neue Mail (`body` leer): zwei Leerzeilen, dann der Block.
/// - Antwort über dem Zitat (`body` beginnt mit `\n\n`): Block zwischen eigenem Text und Zitat.
/// - Antwort unter dem Zitat: Block ans Ende.
pub fn insert(body: &str, block: &str, below_quote: bool) -> String {
    if body.is_empty() {
        return format!("\n\n{block}");
    }
    if below_quote {
        let trimmed = body.trim_end_matches('\n');
        return format!("{trimmed}\n\n\n\n{block}");
    }
    // Eigener Text oben: "\n\n<Zitat>" → "\n\n<Block>\n\n<Zitat>".
    match body.strip_prefix("\n\n") {
        Some(rest) => format!("\n\n{block}\n\n{rest}"),
        None => format!("\n\n{block}\n\n{body}"),
    }
}

/// Setzt eine nachträglich gewählte Signatur in einen Text, der noch keine hat.
///
/// - Neue Mail und Antwort unter dem Zitat: ans Ende.
/// - Antwort über dem Zitat: vor das Zitat, also vor die Zeile „… schrieb:“ über dem ersten `>`;
///   steht der eigene Text noch leer über dem Zitat, wie [`insert`].
pub fn add(body: &str, block: &str, reply_above: bool) -> String {
    let at_end = |body: &str| {
        let own = body.trim_end();
        if own.is_empty() {
            format!("\n\n{block}")
        } else {
            format!("{own}\n\n{block}")
        }
    };
    if !reply_above {
        return at_end(body);
    }
    if body.starts_with("\n\n") {
        return insert(body, block, false);
    }
    let lines: Vec<&str> = body.split('\n').collect();
    let Some(quote) = lines.iter().position(|l| l.starts_with('>')) else {
        return at_end(body);
    };
    let start = if quote > 0 && !lines[quote - 1].trim().is_empty() {
        quote - 1
    } else {
        quote
    };
    let head = lines[..start].join("\n");
    let tail = lines[start..].join("\n");
    format!("{}\n\n{block}\n\n{tail}", head.trim_end_matches('\n'))
}

/// Tauscht den Block `old` gegen `new` (oder entfernt ihn). `None`, wenn `old` nicht mehr
/// unverändert im Text steht – dann bleibt alles, wie es ist.
pub fn swap(body: &str, old: &str, new: Option<&str>) -> Option<String> {
    if old.is_empty() {
        return None;
    }
    let at = body.rfind(old)?;
    // Der Block muss für sich stehen: am Zeilenanfang und bis zum Zeilenende.
    let starts_line = at == 0 || body[..at].ends_with('\n');
    let end = at + old.len();
    let ends_line = end == body.len() || body[end..].starts_with('\n');
    if !starts_line || !ends_line {
        return None;
    }
    Some(match new {
        Some(new) => format!("{}{new}{}", &body[..at], &body[end..]),
        None => {
            // Mitsamt den Leerzeilen davor entfernen.
            let head = body[..at].trim_end_matches('\n');
            let tail = &body[end..];
            if tail.trim().is_empty() {
                head.to_owned()
            } else {
                format!("{head}\n\n{}", tail.trim_start_matches('\n'))
            }
        }
    })
}

/// Neue, eindeutige Kennung für eine Signatur.
pub fn new_id(list: &[Signature]) -> String {
    (1..)
        .map(|n| format!("sig-{n}"))
        .find(|id| list.iter().all(|s| &s.id != id))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_later_lands_before_the_quote_or_at_the_end() {
        let block = "-- \nTim";
        assert_eq!(add("", block, false), "\n\n-- \nTim");
        assert_eq!(add("Hallo\n\n", block, false), "Hallo\n\n-- \nTim");
        // Antwort oben, eigener Text schon geschrieben: zwischen Text und „schrieb“-Zeile.
        assert_eq!(
            add("Danke!\n\nAm Montag schrieb Anna:\n> Hallo", block, true),
            "Danke!\n\n-- \nTim\n\nAm Montag schrieb Anna:\n> Hallo"
        );
        // Noch nichts getippt: wie beim Öffnen.
        assert_eq!(
            add("\n\nAnna schrieb:\n> Hallo", block, true),
            "\n\n-- \nTim\n\nAnna schrieb:\n> Hallo"
        );
        // Kein Zitat (z. B. alles gelöscht): ans Ende.
        assert_eq!(add("Nur Text", block, true), "Nur Text\n\n-- \nTim");
    }

    fn sig(text: &str) -> Signature {
        Signature {
            id: "a".into(),
            name: "A".into(),
            text: text.into(),
            formatted: false,
            html: String::new(),
        }
    }

    #[test]
    fn block_with_and_without_separator() {
        assert_eq!(block(&sig("Tim\n"), true).as_deref(), Some("-- \nTim"));
        assert_eq!(block(&sig("Tim"), false).as_deref(), Some("Tim"));
        assert_eq!(block(&sig("  \n"), true), None);
    }

    #[test]
    fn insert_for_new_mail_and_replies() {
        assert_eq!(insert("", "-- \nTim", false), "\n\n-- \nTim");
        assert_eq!(
            insert("\n\nAm Montag schrieb Anna:\n> Hallo", "-- \nTim", false),
            "\n\n-- \nTim\n\nAm Montag schrieb Anna:\n> Hallo"
        );
        assert_eq!(
            insert("Am Montag schrieb Anna:\n> Hallo\n", "-- \nTim", true),
            "Am Montag schrieb Anna:\n> Hallo\n\n\n\n-- \nTim"
        );
    }

    #[test]
    fn swap_keeps_own_text() {
        let body =
            "Hallo Anna,\n\nbis morgen!\n\n-- \nTim Privat\n\nAm Montag schrieb Anna:\n> Hallo";
        assert_eq!(
            swap(body, "-- \nTim Privat", Some("-- \nTim Büro")).as_deref(),
            Some("Hallo Anna,\n\nbis morgen!\n\n-- \nTim Büro\n\nAm Montag schrieb Anna:\n> Hallo")
        );
    }

    #[test]
    fn changed_signature_stays() {
        let body = "Text\n\n-- \nTim Privat, jetzt mit Handy";
        assert_eq!(swap(body, "-- \nTim Privat", Some("-- \nTim Büro")), None);
        assert_eq!(
            swap("Text\n\n-- \nTim", "-- \nTi", Some("x")),
            None,
            "nur ganze Zeilen"
        );
    }

    #[test]
    fn swap_to_none_removes_block_and_blank_lines() {
        assert_eq!(
            swap("Text\n\n-- \nTim", "-- \nTim", None).as_deref(),
            Some("Text")
        );
        assert_eq!(
            swap("\n\n-- \nTim\n\nZitat", "-- \nTim", None).as_deref(),
            Some("\n\nZitat")
        );
    }

    #[test]
    fn settings_round_trip() {
        let s = Signatures {
            separator: false,
            list: vec![sig("Tim")],
        };
        let text = toml::to_string(&s).unwrap();
        assert!(text.contains("[[signature]]"), "{text}");
        assert_eq!(toml::from_str::<Signatures>(&text).unwrap(), s);
        assert!(
            toml::from_str::<Signatures>("").unwrap().separator,
            "Trennzeile ist Standard"
        );
        assert_eq!(s.block(Some("a")).as_deref(), Some("Tim"));
        assert_eq!(s.block(None), None);
    }

    #[test]
    fn ids_are_unique() {
        let mut list = vec![Signature {
            id: "sig-1".into(),
            ..Signature::default()
        }];
        assert_eq!(new_id(&list), "sig-2");
        list.clear();
        assert_eq!(new_id(&list), "sig-1");
        assert!(find(&list, Some("sig-1")).is_none());
    }
}
