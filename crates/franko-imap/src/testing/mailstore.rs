//! Postfach des Mock-Servers: Ordner mit UIDs, Mod-Sequenzen und Löschprotokoll (für QRESYNC),
//! dazu die Darstellung von ENVELOPE und BODYSTRUCTURE aus der Roh-Mail.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Eine Mail im Mock-Postfach.
#[derive(Debug, Clone)]
pub struct MockMessage {
    pub uid: u32,
    pub modseq: u64,
    pub flags: Vec<String>,
    pub internal_date: i64,
    pub raw: Arc<[u8]>,
}

/// Ein Ordner im Mock-Postfach.
#[derive(Debug, Clone)]
pub struct MockFolder {
    pub name: String,
    pub special_use: Option<String>,
    pub subscribed: bool,
    pub selectable: bool,
    pub uidvalidity: u32,
    pub uidnext: u32,
    pub highestmodseq: u64,
    /// Nach UID sortiert; die Position + 1 ist die Sequenznummer.
    pub messages: Vec<MockMessage>,
    /// Gelöschte UIDs mit der Mod-Sequenz der Löschung (für VANISHED).
    pub expunged: Vec<(u32, u64)>,
}

impl MockFolder {
    pub fn new(name: &str, special_use: Option<&str>, subscribed: bool) -> Self {
        Self {
            name: name.into(),
            special_use: special_use.map(Into::into),
            subscribed,
            selectable: true,
            uidvalidity: 1000 + name.len() as u32,
            uidnext: 1,
            highestmodseq: 1,
            messages: Vec::new(),
            expunged: Vec::new(),
        }
    }

    pub fn next_modseq(&mut self) -> u64 {
        self.highestmodseq += 1;
        self.highestmodseq
    }

    pub fn seq_of(&self, uid: u32) -> Option<usize> {
        self.messages
            .binary_search_by_key(&uid, |m| m.uid)
            .ok()
            .map(|i| i + 1)
    }

    pub fn unseen(&self) -> usize {
        self.messages
            .iter()
            .filter(|m| !m.flags.iter().any(|f| f.eq_ignore_ascii_case("\\Seen")))
            .count()
    }

    pub fn max_uid(&self) -> u32 {
        self.messages.last().map_or(0, |m| m.uid)
    }

    pub fn append(&mut self, raw: &[u8], flags: &[String], internal_date: i64) -> u32 {
        let uid = self.uidnext;
        self.uidnext += 1;
        let modseq = self.next_modseq();
        self.messages.push(MockMessage {
            uid,
            modseq,
            flags: flags.to_vec(),
            internal_date,
            raw: raw.into(),
        });
        uid
    }

    /// Entfernt eine Mail; liefert ihre frühere Sequenznummer.
    pub fn expunge(&mut self, uid: u32) -> Option<usize> {
        let seq = self.seq_of(uid)?;
        self.messages.remove(seq - 1);
        let modseq = self.next_modseq();
        self.expunged.push((uid, modseq));
        Some(seq)
    }
}

/// Das ganze Postfach.
#[derive(Debug, Clone)]
pub struct Mailstore {
    pub folders: Vec<MockFolder>,
    pub delimiter: char,
}

impl Default for Mailstore {
    /// Posteingang, Sonderordner, eine kleine Hierarchie und ein nicht abonnierter Ordner.
    fn default() -> Self {
        let mut parent = MockFolder::new("Projekte", None, true);
        parent.selectable = false;
        Self {
            folders: vec![
                MockFolder::new("INBOX", None, true),
                MockFolder::new("Gesendet", Some("\\Sent"), true),
                MockFolder::new("Entw&APw-rfe", Some("\\Drafts"), true),
                MockFolder::new("Papierkorb", Some("\\Trash"), true),
                MockFolder::new("Archiv", Some("\\Archive"), true),
                MockFolder::new("Archiv/2025", None, true),
                parent,
                MockFolder::new("Projekte/Franko", None, true),
                MockFolder::new("Alt", None, false),
            ],
            delimiter: '/',
        }
    }
}

impl Mailstore {
    /// Wie ein deutsches Gmail-Konto: abonniert sind nur Posteingang und der Behälter `[Gmail]`.
    pub fn gmail() -> Self {
        let mut parent = MockFolder::new("[Gmail]", None, true);
        parent.selectable = false;
        Self {
            folders: vec![
                MockFolder::new("INBOX", None, true),
                MockFolder::new("Vereine", None, false),
                MockFolder::new("Vereine/Chor", None, false),
                parent,
                MockFolder::new("[Gmail]/Alle Nachrichten", Some("\\All"), false),
                MockFolder::new("[Gmail]/Entw&APw-rfe", Some("\\Drafts"), false),
                MockFolder::new("[Gmail]/Gesendet", Some("\\Sent"), false),
                MockFolder::new("[Gmail]/Markiert", Some("\\Flagged"), false),
                MockFolder::new("[Gmail]/Papierkorb", Some("\\Trash"), false),
                MockFolder::new("[Gmail]/Spam", Some("\\Junk"), false),
                MockFolder::new("[Gmail]/Wichtig", Some("\\Important"), false),
            ],
            delimiter: '/',
        }
    }

    /// Wie [`Default`], mit englischen Ordnernamen (englische Screenshots und Tests).
    pub fn english() -> Self {
        let mut parent = MockFolder::new("Projects", None, true);
        parent.selectable = false;
        Self {
            folders: vec![
                MockFolder::new("INBOX", None, true),
                MockFolder::new("Sent", Some("\\Sent"), true),
                MockFolder::new("Drafts", Some("\\Drafts"), true),
                MockFolder::new("Trash", Some("\\Trash"), true),
                MockFolder::new("Archive", Some("\\Archive"), true),
                MockFolder::new("Archive/2025", None, true),
                parent,
                MockFolder::new("Projects/Franko", None, true),
                MockFolder::new("Old", None, false),
            ],
            delimiter: '/',
        }
    }

    pub fn folder(&self, name: &str) -> Option<&MockFolder> {
        self.folders.iter().find(|f| same_name(&f.name, name))
    }

    pub fn folder_mut(&mut self, name: &str) -> Option<&mut MockFolder> {
        self.folders.iter_mut().find(|f| same_name(&f.name, name))
    }

    pub fn has_children(&self, name: &str) -> bool {
        let prefix = format!("{name}{}", self.delimiter);
        self.folders.iter().any(|f| f.name.starts_with(&prefix))
    }
}

pub(crate) fn same_name(a: &str, b: &str) -> bool {
    a == b || (a.eq_ignore_ascii_case("INBOX") && b.eq_ignore_ascii_case("INBOX"))
}

// ------------------------------------------------------------------------------------------------
// Darstellung

/// IMAP-`nstring`: NIL, Quoted-String oder Literal.
pub fn nstring(v: Option<&str>) -> String {
    match v {
        None => "NIL".into(),
        Some(s)
            if s.bytes()
                .all(|b| (0x20..0x7f).contains(&b) && b != b'"' && b != b'\\') =>
        {
            format!("\"{s}\"")
        }
        Some(s) => format!("{{{}}}\r\n{s}", s.len()),
    }
}

/// Mailbox-Name in einer Antwort.
pub fn mailbox(name: &str) -> String {
    nstring(Some(name))
}

/// Kopfzeilen der Roh-Mail (ohne Faltung über mehr als eine Zeile hinaus).
fn headers(raw: &[u8]) -> Vec<(String, String)> {
    let text = String::from_utf8_lossy(raw);
    let head = text.split("\r\n\r\n").next().unwrap_or_default();
    let mut out: Vec<(String, String)> = Vec::new();
    for line in head.split("\r\n") {
        if line.starts_with([' ', '\t']) {
            if let Some(last) = out.last_mut() {
                last.1.push(' ');
                last.1.push_str(line.trim());
            }
        } else if let Some((k, v)) = line.split_once(':') {
            out.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    out
}

/// `BODY[HEADER.FIELDS (REFERENCES)]`: die Kopfzeile (entfaltet) plus Leerzeile.
pub fn references_section(raw: &[u8]) -> String {
    let h = headers(raw);
    match header(&h, "references") {
        Some(v) => format!("References: {v}\r\n\r\n"),
        None => "\r\n".to_owned(),
    }
}

fn header<'a>(h: &'a [(String, String)], name: &str) -> Option<&'a str> {
    h.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

fn address_list(v: Option<&str>) -> String {
    let Some(v) = v else {
        return "NIL".into();
    };
    let mut out = String::from("(");
    for a in v.split(',') {
        let a = a.trim();
        let (name, addr) = match (a.find('<'), a.rfind('>')) {
            (Some(l), Some(r)) if l < r => {
                let n = a[..l].trim().trim_matches('"');
                ((!n.is_empty()).then_some(n), &a[l + 1..r])
            }
            _ => (None, a),
        };
        let (mailbox, host) = addr.split_once('@').unwrap_or((addr, ""));
        out.push_str(&format!(
            "({} NIL {} {})",
            nstring(name),
            nstring(Some(mailbox)),
            nstring(Some(host))
        ));
    }
    out.push(')');
    out
}

pub fn envelope(raw: &[u8]) -> String {
    let h = headers(raw);
    let from = header(&h, "from");
    format!(
        "({} {} {} {} {} {} {} {} {} {})",
        nstring(header(&h, "date")),
        nstring(header(&h, "subject")),
        address_list(from),
        address_list(header(&h, "sender").or(from)),
        address_list(header(&h, "reply-to").or(from)),
        address_list(header(&h, "to")),
        address_list(header(&h, "cc")),
        address_list(header(&h, "bcc")),
        nstring(header(&h, "in-reply-to")),
        nstring(header(&h, "message-id")),
    )
}

pub fn body_structure(raw: &[u8]) -> String {
    let text = String::from_utf8_lossy(raw);
    let body = text.split_once("\r\n\r\n").map_or("", |(_, b)| b);
    format!(
        "(\"TEXT\" \"PLAIN\" (\"CHARSET\" \"UTF-8\") NIL NIL \"8BIT\" {} {})",
        body.len(),
        body.lines().count()
    )
}

/// Eine einfache Test-Mail.
pub fn sample_mail(subject: &str, from: &str, body: &str) -> Vec<u8> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!(
        "From: {from}\r\nTo: Tim <tim@example.org>\r\nSubject: {subject}\r\n\
         Date: Tue, 15 Dec 2026 09:00:00 +0100\r\nMessage-ID: <{}@mock>\r\n\
         Content-Type: text/plain; charset=UTF-8\r\n\r\n{body}\r\n",
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
    .into_bytes()
}
