//! Kleines Adressbuch (ADR 0015): Name, Adressen, Notiz – gespeichert als vCard.
//!
//! Franko ist keine Kontaktverwaltung. Ein Kontakt hat einen Namen, eine oder mehrere Adressen,
//! eine Notiz und Verweise auf OpenPGP-Schlüssel (ADR 0023 §3). Gelesen werden vCard 2.1, 3.0
//! und 4.0 (Zeilenfaltung, Escapes, Quoted-Printable mit Zeichensatz), geschrieben wird vCard
//! 4.0. Alles Übrige einer importierten vCard (Telefon, Foto …) lässt Franko weg.
//!
//! Schlüssel stehen in `contacts.vcf` nur als Verweis `KEY;PREF=1:openpgp4fpr:<Fingerabdruck>`;
//! die Schlüssel selbst liegen in der Schlüsselablage. Beim Export mit Schlüsseln bettet Franko
//! sie als `data:`-URI ein; eingebettete Schlüssel einer importierten vCard (4.0 `data:`, 3.0
//! `ENCODING=b`) landen in [`Contact::embedded`], bis die App sie importiert hat.

use base64::Engine as _;
use sha2::{Digest, Sha256};

/// Ein Kontakt.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Contact {
    /// Eindeutige Kennung (aus der vCard oder von Franko vergeben).
    pub uid: String,
    pub name: String,
    /// Adressen in der Reihenfolge der vCard; die erste ist die bevorzugte.
    pub emails: Vec<String>,
    pub note: String,
    /// Fingerabdrücke von OpenPGP-Schlüsseln (Großbuchstaben, ohne Leerzeichen).
    pub keys: Vec<String>,
    /// Eingebettete Schlüssel aus einem Import (binär oder armored) – nur bis die App sie in die
    /// Ablage übernommen hat; nie geschrieben.
    pub embedded: Vec<Vec<u8>>,
}

impl Contact {
    /// Neuer Kontakt mit einer Adresse; die Kennung folgt aus der Adresse.
    pub fn new(name: &str, email: &str) -> Self {
        Self {
            uid: uid_for(email, name),
            name: name.trim().to_owned(),
            emails: vec![email.trim().to_owned()],
            ..Self::default()
        }
    }

    /// Hat der Kontakt diese Adresse (Groß-/Kleinschreibung egal)?
    pub fn has(&self, email: &str) -> bool {
        self.emails
            .iter()
            .any(|e| e.eq_ignore_ascii_case(email.trim()))
    }

    /// Name zum Anzeigen: der Name, sonst die erste Adresse.
    pub fn label(&self) -> &str {
        if self.name.is_empty() {
            self.emails.first().map_or("", String::as_str)
        } else {
            &self.name
        }
    }
}

/// Kennung für einen Kontakt ohne eigene UID.
fn uid_for(email: &str, name: &str) -> String {
    let digest = Sha256::digest(format!("{}\n{}", email.trim().to_lowercase(), name.trim()));
    let hex: String = digest.iter().take(12).map(|b| format!("{b:02x}")).collect();
    format!("franko-{hex}")
}

/// Ergebnis eines Imports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Imported {
    /// Neue Kontakte.
    pub added: usize,
    /// Kontakte, die es (über eine Adresse) schon gab und die ergänzt wurden.
    pub merged: usize,
    /// vCards ohne Adresse, die Franko übersprungen hat.
    pub skipped: usize,
}

/// Das Adressbuch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddressBook {
    pub contacts: Vec<Contact>,
}

impl AddressBook {
    /// Liest eine vCard-Datei; vCards ohne Adresse zählen als übersprungen.
    pub fn parse(text: &str) -> (Self, usize) {
        let (contacts, skipped) = parse(text);
        (Self { contacts }, skipped)
    }

    /// Schreibt alle Kontakte als vCard 4.0; Schlüssel als Verweis.
    pub fn to_vcard(&self) -> String {
        self.contacts.iter().map(|c| write(c, &|_| None)).collect()
    }

    /// Wie [`AddressBook::to_vcard`], aber mit eingebetteten Schlüsseln, soweit `key` sie für
    /// einen Fingerabdruck liefert (Export **Mit Schlüsseln exportieren**).
    pub fn to_vcard_with_keys(&self, key: impl Fn(&str) -> Option<Vec<u8>>) -> String {
        self.contacts.iter().map(|c| write(c, &key)).collect()
    }

    /// Gleicht die Schlüssel der Kontakte mit der Schlüsselablage ab: je Adresse der dort
    /// angenommene Schlüssel (`accepted`), dazu Verweise auf Schlüssel, die die Ablage nicht
    /// kennt (`known`) – die sucht die App noch. `true`, wenn sich etwas geändert hat.
    pub fn sync_keys(
        &mut self,
        accepted: impl Fn(&str) -> Option<String>,
        known: impl Fn(&str) -> bool,
    ) -> bool {
        let mut changed = false;
        for c in &mut self.contacts {
            let mut keys: Vec<String> = Vec::new();
            for e in &c.emails {
                if let Some(fpr) = accepted(e)
                    && !keys.contains(&fpr)
                {
                    keys.push(fpr);
                }
            }
            for k in &c.keys {
                if !known(k) && !keys.contains(k) {
                    keys.push(k.clone());
                }
            }
            if keys != c.keys {
                c.keys = keys;
                changed = true;
            }
        }
        changed
    }

    /// Der Kontakt mit dieser Adresse.
    pub fn find(&self, email: &str) -> Option<&Contact> {
        self.contacts.iter().find(|c| c.has(email))
    }

    /// Nimmt einen Absender auf. Gibt es die Adresse schon, bekommt ein Kontakt ohne Namen den
    /// Namen; sonst entsteht ein neuer Kontakt. `true`, wenn sich etwas geändert hat.
    pub fn add(&mut self, name: &str, email: &str) -> bool {
        let email = email.trim();
        if email.is_empty() {
            return false;
        }
        if let Some(c) = self.contacts.iter_mut().find(|c| c.has(email)) {
            if c.name.is_empty() && !name.trim().is_empty() {
                c.name = name.trim().to_owned();
                return true;
            }
            return false;
        }
        self.contacts.push(Contact::new(name, email));
        self.sort();
        true
    }

    /// Entfernt einen Kontakt und gibt ihn zurück (für „Rückgängig“).
    pub fn remove(&mut self, uid: &str) -> Option<Contact> {
        let i = self.contacts.iter().position(|c| c.uid == uid)?;
        Some(self.contacts.remove(i))
    }

    /// Setzt einen Kontakt ein oder ersetzt den mit gleicher Kennung.
    pub fn put(&mut self, contact: Contact) {
        match self.contacts.iter_mut().find(|c| c.uid == contact.uid) {
            Some(c) => *c = contact,
            None => self.contacts.push(contact),
        }
        self.sort();
    }

    /// Übernimmt Kontakte aus einem Import. Gleiche Adresse = gleicher Kontakt: fehlende
    /// Adressen, Namen und Notizen werden ergänzt, Vorhandenes bleibt.
    pub fn import(&mut self, other: Vec<Contact>, skipped: usize) -> Imported {
        let mut report = Imported {
            skipped,
            ..Imported::default()
        };
        for new in other {
            match self
                .contacts
                .iter_mut()
                .find(|c| new.emails.iter().any(|e| c.has(e)))
            {
                Some(c) => {
                    for e in &new.emails {
                        if !c.has(e) {
                            c.emails.push(e.clone());
                        }
                    }
                    if c.name.is_empty() {
                        c.name = new.name.clone();
                    }
                    if c.note.is_empty() {
                        c.note = new.note.clone();
                    }
                    for k in &new.keys {
                        if !c.keys.contains(k) {
                            c.keys.push(k.clone());
                        }
                    }
                    c.embedded.extend(new.embedded.iter().cloned());
                    report.merged += 1;
                }
                None => {
                    self.contacts.push(new);
                    report.added += 1;
                }
            }
        }
        self.sort();
        report
    }

    /// Vorschläge für ein Adressfeld: Namen, deren Wort mit der Eingabe beginnt, oder Adressen,
    /// die sie enthalten. Ergebnis: (Name, Adresse), höchstens `limit`.
    pub fn suggest(&self, query: &str, limit: usize) -> Vec<(String, String)> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for c in &self.contacts {
            let by_name = c
                .name
                .to_lowercase()
                .split_whitespace()
                .any(|w| w.starts_with(&q))
                || c.name.to_lowercase().starts_with(&q);
            for e in &c.emails {
                if by_name || e.to_lowercase().contains(&q) {
                    out.push((c.name.clone(), e.clone()));
                    if out.len() == limit {
                        return out;
                    }
                }
            }
        }
        out
    }

    fn sort(&mut self) {
        self.contacts.sort_by_key(|c| c.label().to_lowercase());
    }
}

// ---- vCard lesen ----

/// Eine Inhaltszeile: Name (groß), Parameter (Name groß, Wert), Wert.
struct Line {
    name: String,
    params: Vec<(String, String)>,
    value: String,
}

impl Line {
    fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// vCard 2.1 schreibt `;QUOTED-PRINTABLE` auch ohne `ENCODING=`.
    fn quoted_printable(&self) -> bool {
        self.param("ENCODING")
            .is_some_and(|v| v.eq_ignore_ascii_case("QUOTED-PRINTABLE"))
            || self
                .params
                .iter()
                .any(|(n, v)| v.is_empty() && n == "QUOTED-PRINTABLE")
    }
}

/// Zeilen entfalten: Fortsetzungszeilen beginnen mit Leerzeichen oder Tab; Quoted-Printable
/// setzt mit `=` am Zeilenende fort.
fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut qp_open = false;
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if qp_open && let Some(last) = out.last_mut() {
            last.pop(); // das `=`
            last.push_str(line);
            qp_open = last.ends_with('=') && is_qp_line(last);
            continue;
        }
        if let Some(rest) = line.strip_prefix([' ', '\t'])
            && let Some(last) = out.last_mut()
        {
            last.push_str(rest);
        } else {
            out.push(line.to_owned());
        }
        if let Some(last) = out.last() {
            qp_open = last.ends_with('=') && is_qp_line(last);
        }
    }
    out
}

fn is_qp_line(line: &str) -> bool {
    line.split(':')
        .next()
        .is_some_and(|head| head.to_ascii_uppercase().contains("QUOTED-PRINTABLE"))
}

fn content_line(line: &str) -> Option<Line> {
    // Doppelpunkt außerhalb von Anführungszeichen trennt Kopf und Wert.
    let mut quoted = false;
    let colon = line.char_indices().find_map(|(i, c)| match c {
        '"' => {
            quoted = !quoted;
            None
        }
        ':' if !quoted => Some(i),
        _ => None,
    })?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut parts = head.split(';');
    let name = parts.next()?;
    // Gruppe vor dem Punkt (`item1.EMAIL`) weglassen.
    let name = name
        .rsplit('.')
        .next()
        .unwrap_or(name)
        .trim()
        .to_ascii_uppercase();
    let params = parts
        .map(|p| match p.split_once('=') {
            Some((n, v)) => (
                n.trim().to_ascii_uppercase(),
                v.trim().trim_matches('"').to_owned(),
            ),
            None => (p.trim().to_ascii_uppercase(), String::new()),
        })
        .collect();
    Some(Line {
        name,
        params,
        value: value.to_owned(),
    })
}

fn decode(line: &Line) -> String {
    let raw = if line.quoted_printable() {
        let bytes = qp_decode(&line.value);
        match line
            .param("CHARSET")
            .map(str::to_ascii_uppercase)
            .as_deref()
        {
            Some("ISO-8859-1" | "LATIN1" | "WINDOWS-1252") => {
                bytes.iter().map(|&b| char::from(b)).collect()
            }
            _ => String::from_utf8_lossy(&bytes).into_owned(),
        }
    } else {
        line.value.clone()
    };
    unescape(&raw)
}

fn qp_decode(value: &str) -> Vec<u8> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'='
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push(h * 16 + l);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Teile eines strukturierten Werts (`N:Familie;Vorname;…`), ohne Escapes aufzulösen.
fn components(value: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next) = chars.next()
                    && let Some(last) = out.last_mut()
                {
                    last.push('\\');
                    last.push(next);
                }
            }
            ';' => out.push(String::new()),
            _ => {
                if let Some(last) = out.last_mut() {
                    last.push(c);
                }
            }
        }
    }
    out.into_iter()
        .map(|p| unescape(&p).trim().to_owned())
        .collect()
}

fn parse(text: &str) -> (Vec<Contact>, usize) {
    let mut contacts = Vec::new();
    let mut skipped = 0;
    let mut card: Option<(Contact, Option<String>)> = None;
    for raw in unfold(text) {
        let Some(line) = content_line(&raw) else {
            continue;
        };
        match line.name.as_str() {
            "BEGIN" if line.value.trim().eq_ignore_ascii_case("VCARD") => {
                card = Some((Contact::default(), None));
            }
            "END" if line.value.trim().eq_ignore_ascii_case("VCARD") => {
                let Some((mut c, structured)) = card.take() else {
                    continue;
                };
                if c.name.is_empty()
                    && let Some(n) = structured
                {
                    c.name = n;
                }
                c.emails.retain(|e| e.contains('@'));
                if c.emails.is_empty() {
                    skipped += 1;
                    continue;
                }
                if c.uid.is_empty() {
                    c.uid = uid_for(&c.emails[0], &c.name);
                }
                contacts.push(c);
            }
            _ => {
                let Some((c, structured)) = card.as_mut() else {
                    continue;
                };
                match line.name.as_str() {
                    "FN" => c.name = decode(&line).trim().to_owned(),
                    "N" => {
                        // Familie;Vorname;weitere;Präfix;Suffix → „Präfix Vorname weitere Familie Suffix“
                        let raw = if line.quoted_printable() {
                            let bytes = qp_decode(&line.value);
                            String::from_utf8_lossy(&bytes).into_owned()
                        } else {
                            line.value.clone()
                        };
                        let p = components(&raw);
                        let get = |i: usize| p.get(i).map_or("", String::as_str);
                        let name = [get(3), get(1), get(2), get(0), get(4)]
                            .iter()
                            .filter(|s| !s.is_empty())
                            .copied()
                            .collect::<Vec<_>>()
                            .join(" ");
                        if !name.is_empty() {
                            *structured = Some(name);
                        }
                    }
                    "EMAIL" => {
                        let email = decode(&line)
                            .trim()
                            .trim_start_matches("mailto:")
                            .to_owned();
                        if !email.is_empty() && !c.has(&email) {
                            c.emails.push(email);
                        }
                    }
                    "NOTE" => c.note = decode(&line).trim().to_owned(),
                    "UID" => c.uid = decode(&line).trim().to_owned(),
                    "KEY" => read_key(&line, c),
                    _ => {}
                }
            }
        }
    }
    (contacts, skipped)
}

/// Größter eingebetteter Schlüssel, den Franko aus einer vCard übernimmt.
const MAX_EMBEDDED: usize = 1024 * 1024;

/// `KEY`: Verweis per Fingerabdruck (`openpgp4fpr:`), eingebettet als `data:`-URI (4.0) oder als
/// Base64-Wert mit `TYPE=PGP` (3.0, 2.1). X.509-Schlüssel und Adressen im Netz lässt Franko weg.
fn read_key(line: &Line, c: &mut Contact) {
    let value = line.value.trim();
    let lower = value.to_ascii_lowercase();
    if let Some(fpr) = lower.strip_prefix("openpgp4fpr:") {
        let fpr: String = fpr
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .collect::<String>()
            .to_ascii_uppercase();
        if matches!(fpr.len(), 40 | 64)
            && fpr.chars().all(|ch| ch.is_ascii_hexdigit())
            && !c.keys.contains(&fpr)
        {
            c.keys.push(fpr);
        }
        return;
    }
    let data = if let Some(rest) = lower.strip_prefix("data:") {
        // data:<Medientyp>[;Parameter];base64,<Daten>
        let Some((meta, _)) = rest.split_once(',') else {
            return;
        };
        let mut parts = meta.split(';');
        let pgp = parts.next() == Some("application/pgp-keys");
        if !(pgp && parts.any(|p| p == "base64")) {
            return;
        }
        value.split_once(',').map(|(_, d)| d)
    } else {
        let base64 = line
            .param("ENCODING")
            .is_some_and(|v| v.eq_ignore_ascii_case("b") || v.eq_ignore_ascii_case("base64"));
        let pgp = line.params.iter().any(|(n, v)| match n.as_str() {
            "TYPE" => v.split(',').any(|t| {
                t.eq_ignore_ascii_case("pgp") || t.eq_ignore_ascii_case("application/pgp-keys")
            }),
            "MEDIATYPE" => v.eq_ignore_ascii_case("application/pgp-keys"),
            "PGP" => v.is_empty(),
            _ => false,
        });
        (base64 && pgp).then_some(value)
    };
    let Some(data) = data else {
        return;
    };
    let clean: String = data.chars().filter(|ch| !ch.is_whitespace()).collect();
    if clean.len() > MAX_EMBEDDED * 4 / 3 + 4 {
        return;
    }
    if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(clean)
        && !bytes.is_empty()
    {
        c.embedded.push(bytes);
    }
}

// ---- vCard schreiben ----

fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ',' => out.push_str("\\,"),
            ';' => out.push_str("\\;"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            _ => out.push(c),
        }
    }
    out
}

/// Faltet eine Zeile nach höchstens 75 Bytes (an Zeichengrenzen) und hängt CRLF an.
fn fold(line: &str, out: &mut String) {
    let mut width = 0;
    for c in line.chars() {
        let len = c.len_utf8();
        if width + len > 75 {
            out.push_str("\r\n ");
            width = 1;
        }
        out.push(c);
        width += len;
    }
    out.push_str("\r\n");
}

fn write(c: &Contact, embed: &dyn Fn(&str) -> Option<Vec<u8>>) -> String {
    let mut out = String::new();
    out.push_str("BEGIN:VCARD\r\nVERSION:4.0\r\n");
    fold(&format!("UID:{}", escape(&c.uid)), &mut out);
    fold(&format!("FN:{}", escape(&c.name)), &mut out);
    for e in &c.emails {
        fold(&format!("EMAIL:{}", escape(e)), &mut out);
    }
    if !c.note.is_empty() {
        fold(&format!("NOTE:{}", escape(&c.note)), &mut out);
    }
    for (i, fpr) in c.keys.iter().enumerate() {
        // Der Wert ist eine URI: keine Escapes.
        let pref = if i == 0 { ";PREF=1" } else { "" };
        match embed(fpr) {
            Some(data) => fold(
                &format!(
                    "KEY{pref}:data:application/pgp-keys;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(data)
                ),
                &mut out,
            ),
            None => fold(&format!("KEY{pref}:openpgp4fpr:{fpr}"), &mut out),
        }
    }
    out.push_str("END:VCARD\r\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vcard_4_roundtrip_with_escapes_and_folding() {
        let mut book = AddressBook::default();
        book.add("Müller, Anna; Dr.", "anna@example.org");
        book.contacts[0].note = "Zeile 1\nZeile 2 – mit einem sehr langen Text, der über fünfundsiebzig Bytes hinausgeht".into();
        book.contacts[0].emails.push("a.mueller@example.com".into());
        let text = book.to_vcard();
        assert!(text.contains("FN:Müller\\, Anna\\; Dr.\r\n"));
        assert!(text.lines().all(|l| l.len() <= 76), "gefaltet:\n{text}");
        let (back, skipped) = AddressBook::parse(&text);
        assert_eq!(skipped, 0);
        assert_eq!(back, book);
    }

    #[test]
    fn vcard_3_with_structured_name_groups_and_types() {
        let text = "BEGIN:VCARD\nVERSION:3.0\nN:Smith;John;Q.;Mr.;Jr.\nitem1.EMAIL;TYPE=INTERNET,PREF:john@example.org\nEMAIL;type=work:JOHN@example.org\nEMAIL:mailto:js@example.com\nTEL:+49 30 1234\nEND:VCARD\n";
        let (book, _) = AddressBook::parse(text);
        let c = &book.contacts[0];
        assert_eq!(c.name, "Mr. John Q. Smith Jr.");
        assert_eq!(
            c.emails,
            ["john@example.org", "js@example.com"],
            "doppelt ohne Groß/klein"
        );
        assert!(c.uid.starts_with("franko-"));
    }

    #[test]
    fn vcard_2_1_quoted_printable_and_charsets() {
        let text = "BEGIN:VCARD\r\nVERSION:2.1\r\nFN;CHARSET=UTF-8;ENCODING=QUOTED-PRINTABLE:J=C3=BCrgen =\r\nSch=C3=B6n\r\nEMAIL;INTERNET:juergen@example.org\r\nNOTE;CHARSET=ISO-8859-1;QUOTED-PRINTABLE:Gr=FC=DFe\r\nEND:VCARD\r\n";
        let (book, _) = AddressBook::parse(text);
        let c = &book.contacts[0];
        assert_eq!(c.name, "Jürgen Schön");
        assert_eq!(c.note, "Grüße");
        assert_eq!(c.emails, ["juergen@example.org"]);
    }

    #[test]
    fn folded_lines_and_cards_without_address() {
        let text = "BEGIN:VCARD\nVERSION:4.0\nFN:Sehr langer\n  Name\nEMAIL:x@example.org\nEND:VCARD\nBEGIN:VCARD\nFN:Nur Telefon\nTEL:123\nEND:VCARD\nMüll\n";
        let (book, skipped) = AddressBook::parse(text);
        assert_eq!(book.contacts.len(), 1);
        assert_eq!(book.contacts[0].name, "Sehr langer Name");
        assert_eq!(skipped, 1);
    }

    #[test]
    fn add_names_an_existing_address_and_ignores_duplicates() {
        let mut book = AddressBook::default();
        assert!(book.add("", "bob@example.org"));
        assert!(book.add("Bob Jones", "BOB@example.org"), "Name ergänzt");
        assert!(!book.add("Robert", "bob@example.org"), "Name bleibt");
        assert_eq!(book.contacts.len(), 1);
        assert_eq!(book.contacts[0].name, "Bob Jones");
        assert!(!book.add("Leer", "  "));
    }

    #[test]
    fn import_merges_by_address() {
        let mut book = AddressBook::default();
        book.add("Anna", "anna@example.org");
        let (other, skipped) = AddressBook::parse(
            "BEGIN:VCARD\nFN:Anna Smith\nEMAIL:anna@example.org\nEMAIL:anna@work.example\nNOTE:Kollegin\nEND:VCARD\nBEGIN:VCARD\nFN:Carol\nEMAIL:carol@example.org\nEND:VCARD\nBEGIN:VCARD\nFN:ohne\nEND:VCARD\n",
        );
        let report = book.import(other.contacts, skipped);
        assert_eq!(
            report,
            Imported {
                added: 1,
                merged: 1,
                skipped: 1
            }
        );
        let anna = book.find("anna@work.example").unwrap();
        assert_eq!(anna.name, "Anna", "vorhandener Name bleibt");
        assert_eq!(anna.note, "Kollegin");
        assert_eq!(book.contacts.len(), 2);
    }

    #[test]
    fn suggestions_by_name_word_and_address() {
        let mut book = AddressBook::default();
        book.add("Anna Smith", "anna@example.org");
        book.add("Bob Jones", "bob@smithery.example");
        book.add("Carol White", "carol@example.org");
        let names =
            |q: &str| -> Vec<String> { book.suggest(q, 5).into_iter().map(|(_, e)| e).collect() };
        assert_eq!(names("smi"), ["anna@example.org", "bob@smithery.example"]);
        assert_eq!(names("white"), ["carol@example.org"]);
        assert_eq!(names("CAROL@"), ["carol@example.org"]);
        assert!(names(" ").is_empty());
        assert_eq!(book.suggest("example", 2).len(), 2, "Grenze");
    }

    const FPR: &str = "0123456789ABCDEF0123456789ABCDEF01234567";

    #[test]
    fn keys_are_written_as_fingerprint_and_embedded_on_export() {
        let mut book = AddressBook::default();
        book.add("Anna", "anna@example.org");
        book.contacts[0].keys = vec![FPR.into(), "AB".repeat(32)];
        let text = book.to_vcard();
        assert!(
            text.contains(&format!("KEY;PREF=1:openpgp4fpr:{FPR}\r\n")),
            "{text}"
        );
        assert!(
            text.contains("KEY:openpgp4fpr:ABAB"),
            "zweiter ohne PREF: {text}"
        );
        let (back, _) = AddressBook::parse(&text);
        assert_eq!(back, book);

        let data: Vec<u8> = (0..=255u8).cycle().take(700).collect();
        let with = book.to_vcard_with_keys(|f| (f == FPR).then(|| data.clone()));
        assert!(with.contains("KEY;PREF=1:data:application/pgp-keys;base64,"));
        assert!(!with.contains(&format!("openpgp4fpr:{FPR}")), "{with}");
        assert!(with.lines().all(|l| l.len() <= 76), "gefaltet");
        let (back, _) = AddressBook::parse(&with);
        let c = &back.contacts[0];
        assert_eq!(c.embedded, [data]);
        assert_eq!(
            c.keys,
            ["AB".repeat(32)],
            "den eingebetteten Fingerabdruck kennt erst die Ablage"
        );
    }

    #[test]
    fn embedded_keys_from_vcard_4_3_and_2_1() {
        let b64 = base64::engine::general_purpose::STANDARD.encode(b"\x99\x01\x0dschluessel");
        let (half1, half2) = b64.split_at(8);
        let text = format!(
            "BEGIN:VCARD\nVERSION:4.0\nFN:Vier\nEMAIL:vier@example.org\nKEY;MEDIATYPE=application/pgp-keys:data:application/pgp-keys;base64,{b64}\nKEY:https://example.org/key.asc\nKEY:openpgp4fpr:{lower}\nEND:VCARD\n\
             BEGIN:VCARD\nVERSION:3.0\nFN:Drei\nEMAIL:drei@example.org\nKEY;TYPE=PGP;ENCODING=b:{b64}\nKEY;TYPE=X509;ENCODING=b:{b64}\nEND:VCARD\n\
             BEGIN:VCARD\nVERSION:2.1\nFN:Zwei\nEMAIL:zwei@example.org\nKEY;PGP;ENCODING=BASE64:\n {half1}\n {half2}\n\nEND:VCARD\n",
            lower = FPR.to_ascii_lowercase()
        );
        let (book, skipped) = AddressBook::parse(&text);
        assert_eq!(skipped, 0);
        for c in &book.contacts {
            assert_eq!(
                c.embedded,
                [b"\x99\x01\x0dschluessel".to_vec()],
                "{}",
                c.name
            );
        }
        let vier = book.find("vier@example.org").unwrap();
        assert_eq!(vier.keys, [FPR], "Fingerabdruck in Großbuchstaben");
        assert!(book.find("drei@example.org").unwrap().keys.is_empty());
    }

    #[test]
    fn import_adds_keys_to_an_existing_contact() {
        let mut book = AddressBook::default();
        book.add("Anna", "anna@example.org");
        let (other, _) = AddressBook::parse(&format!(
            "BEGIN:VCARD\nFN:Anna\nEMAIL:anna@example.org\nKEY;PREF=1:openpgp4fpr:{FPR}\nEND:VCARD\n"
        ));
        book.import(other.contacts, 0);
        assert_eq!(book.contacts[0].keys, [FPR]);
    }

    #[test]
    fn keys_follow_the_key_store() {
        let mut book = AddressBook::default();
        book.add("Anna", "anna@example.org");
        book.contacts[0].emails.push("a@work.example".into());
        book.contacts[0].keys = vec!["OLD".into(), "DANGLING".into()];
        let accepted = |e: &str| (e == "a@work.example").then(|| "NEW".to_owned());
        let known = |f: &str| f != "DANGLING";
        assert!(book.sync_keys(accepted, known));
        assert_eq!(
            book.contacts[0].keys,
            ["NEW", "DANGLING"],
            "angenommener Schlüssel, unbekannter Verweis bleibt, ersetzter fällt weg"
        );
        assert!(!book.sync_keys(accepted, known), "nichts mehr zu tun");
    }

    #[test]
    fn remove_and_put_back() {
        let mut book = AddressBook::default();
        book.add("Anna", "anna@example.org");
        book.add("Bob", "bob@example.org");
        let uid = book.contacts[0].uid.clone();
        let removed = book.remove(&uid).unwrap();
        assert_eq!(book.contacts.len(), 1);
        book.put(removed);
        assert_eq!(book.contacts[0].name, "Anna", "sortiert");
    }
}
