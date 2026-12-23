//! Server-Antworten: Einordnung (getaggt, ungetaggt, Fortsetzung), Statuszeilen mit
//! Response-Codes und Capabilities. Datenantworten (LIST, FETCH …) parst `imap-proto` bei Bedarf;
//! was es nicht kennt, wird übersprungen statt die Sitzung zu beenden (ADR 0003).

use std::fmt;

/// Eine vollständige Antwort inklusive Literale und CRLF.
#[derive(Clone, PartialEq, Eq)]
pub struct Response {
    bytes: Vec<u8>,
    /// Ordnernamen kommen als UTF-8 (nach `ENABLE UTF8=ACCEPT`).
    utf8: bool,
}

impl fmt::Debug for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Inhalte (Betreffzeilen, Adressen) gehören nicht in Debug-Ausgaben.
        write!(f, "Response({}, {} Bytes)", self.label(), self.bytes.len())
    }
}

/// Art der Antwort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind<'a> {
    /// `+ …` – Text nach dem Plus (bei AUTHENTICATE Base64).
    Continuation(&'a str),
    /// `<tag> …`
    Tagged(&'a str),
    /// `* …`
    Untagged,
}

/// Status einer Statuszeile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    No,
    Bad,
    PreAuth,
    Bye,
}

/// Response-Code in eckigen Klammern, z. B. `[CAPABILITY IMAP4rev1 …]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    /// Name in Großbuchstaben.
    pub name: String,
    pub args: String,
}

/// `OK`/`NO`/`BAD`/`PREAUTH`/`BYE` mit Code und Text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusLine {
    pub status: Status,
    pub code: Option<Code>,
    pub text: String,
}

impl StatusLine {
    pub fn code_is(&self, name: &str) -> bool {
        self.code.as_ref().is_some_and(|c| c.name == name)
    }
}

impl Response {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self { bytes, utf8: false }
    }

    /// Antwort einer Sitzung, in der `UTF8=ACCEPT` gilt (oder nicht).
    pub(crate) fn with_utf8(bytes: Vec<u8>, utf8: bool) -> Self {
        Self { bytes, utf8 }
    }

    /// Ordnername aus dieser Antwort, wie ihn Franko überall führt: in modifiziertem UTF-7.
    pub(crate) fn mailbox_name(&self, name: &str) -> String {
        if self.utf8 {
            franko_core::mailbox::encode_mutf7(name)
        } else {
            name.to_owned()
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Erste Zeile ohne CRLF.
    fn first_line(&self) -> &[u8] {
        let end = self
            .bytes
            .windows(2)
            .position(|w| w == b"\r\n")
            .unwrap_or(self.bytes.len());
        &self.bytes[..end]
    }

    pub fn kind(&self) -> Kind<'_> {
        let line = self.first_line();
        if line.first() == Some(&b'+') {
            let text = line.get(2..).unwrap_or_default();
            return Kind::Continuation(std::str::from_utf8(text).unwrap_or_default().trim());
        }
        if line.starts_with(b"* ") || line == b"*" {
            return Kind::Untagged;
        }
        let tag_end = line.iter().position(|b| *b == b' ').unwrap_or(line.len());
        Kind::Tagged(std::str::from_utf8(&line[..tag_end]).unwrap_or_default())
    }

    /// Statuszeile, falls es eine ist (`* OK …`, `A1 NO …`).
    pub fn status(&self) -> Option<StatusLine> {
        let line = std::str::from_utf8(self.first_line()).ok()?;
        let (_, rest) = line.split_once(' ')?;
        let (word, rest) = rest.split_once(' ').unwrap_or((rest, ""));
        let status = match word.to_ascii_uppercase().as_str() {
            "OK" => Status::Ok,
            "NO" => Status::No,
            "BAD" => Status::Bad,
            "PREAUTH" => Status::PreAuth,
            "BYE" => Status::Bye,
            _ => return None,
        };
        let rest = rest.trim_start();
        let (code, text) = match rest.strip_prefix('[') {
            Some(inner) => match inner.split_once(']') {
                Some((code, text)) => {
                    let (name, args) = code.split_once(' ').unwrap_or((code, ""));
                    (
                        Some(Code {
                            name: name.to_ascii_uppercase(),
                            args: args.to_owned(),
                        }),
                        text.trim_start(),
                    )
                }
                None => (None, rest),
            },
            None => (None, rest),
        };
        Some(StatusLine {
            status,
            code,
            text: text.to_owned(),
        })
    }

    /// Capabilities aus `* CAPABILITY …` oder einem `[CAPABILITY …]`-Code.
    pub fn capabilities(&self) -> Option<Capabilities> {
        let line = std::str::from_utf8(self.first_line()).ok()?;
        let mut words = line.split(' ');
        if words.next() == Some("*") {
            let mut rest = words.clone();
            if rest
                .next()
                .is_some_and(|w| w.eq_ignore_ascii_case("CAPABILITY"))
            {
                return Some(Capabilities::parse(rest));
            }
        }
        let status = self.status()?;
        let code = status.code?;
        (code.name == "CAPABILITY").then(|| Capabilities::parse(code.args.split(' ')))
    }

    /// Mit `imap-proto` geparst; `None`, wenn der Parser die Antwort nicht kennt.
    pub fn parsed(&self) -> Option<imap_proto::Response<'_>> {
        match imap_proto::Response::parse(&self.bytes) {
            Ok((&[], r)) => Some(r),
            _ => None,
        }
    }

    /// Kurzbezeichnung für Logs ohne Inhalt: `* CAPABILITY`, `* FETCH`, `A3 OK`, `+`.
    pub fn label(&self) -> String {
        let line = String::from_utf8_lossy(self.first_line());
        let mut words = line.split(' ').filter(|w| !w.is_empty());
        let first = words.next().unwrap_or_default();
        if first == "+" {
            return "+".into();
        }
        let second = words.next().unwrap_or_default();
        let word = if second.bytes().all(|b| b.is_ascii_digit()) && !second.is_empty() {
            words.next().unwrap_or_default()
        } else {
            second
        };
        let word: String = word
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '.')
            .take(24)
            .collect();
        format!("{first} {}", word.to_ascii_uppercase())
    }
}

/// Fähigkeiten des Servers (Großbuchstaben).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Capabilities {
    items: Vec<String>,
}

impl Capabilities {
    pub fn parse<'a>(words: impl Iterator<Item = &'a str>) -> Self {
        let mut items: Vec<String> = words
            .filter(|w| !w.is_empty())
            .map(|w| w.to_ascii_uppercase())
            .collect();
        items.sort();
        items.dedup();
        Self { items }
    }

    pub fn has(&self, name: &str) -> bool {
        self.items.iter().any(|c| c.eq_ignore_ascii_case(name))
    }

    /// SASL-Verfahren aus `AUTH=…`.
    pub fn auth_mechanisms(&self) -> Vec<String> {
        self.items
            .iter()
            .filter_map(|c| c.strip_prefix("AUTH=").map(str::to_owned))
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.items.iter().map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn r(s: &str) -> Response {
        Response::new(s.as_bytes().to_vec())
    }

    #[test]
    fn kinds() {
        assert_eq!(r("+ dGVzdA==\r\n").kind(), Kind::Continuation("dGVzdA=="));
        assert_eq!(r("+\r\n").kind(), Kind::Continuation(""));
        assert_eq!(r("* OK hi\r\n").kind(), Kind::Untagged);
        assert_eq!(r("F0003 OK done\r\n").kind(), Kind::Tagged("F0003"));
    }

    #[test]
    fn status_with_unknown_code() {
        let s = r("F1 NO [AUTHENTICATIONFAILED] Authentication failed.\r\n")
            .status()
            .unwrap();
        assert_eq!(s.status, Status::No);
        assert!(s.code_is("AUTHENTICATIONFAILED"));
        assert_eq!(s.text, "Authentication failed.");
        let s = r("* ok [UIDVALIDITY 42] x\r\n").status().unwrap();
        assert_eq!(s.code.unwrap().args, "42");
        assert_eq!(r("* 3 EXISTS\r\n").status(), None);
        assert_eq!(r("* BYE\r\n").status().unwrap().status, Status::Bye);
    }

    #[test]
    fn capabilities_from_data_and_code() {
        let c = r("* CAPABILITY IMAP4rev1 AUTH=PLAIN auth=scram-sha-256 IDLE\r\n")
            .capabilities()
            .unwrap();
        assert!(c.has("idle"));
        assert_eq!(c.auth_mechanisms(), vec!["PLAIN", "SCRAM-SHA-256"]);
        let c = r("* OK [CAPABILITY IMAP4rev1 STARTTLS LOGINDISABLED] ready\r\n")
            .capabilities()
            .unwrap();
        assert!(c.has("STARTTLS") && c.has("LOGINDISABLED"));
        assert!(r("* OK ready\r\n").capabilities().is_none());
    }

    #[test]
    fn unknown_responses_do_not_parse_but_have_labels() {
        let x = r("* XUNKNOWN vendor stuff\r\n");
        assert!(x.parsed().is_none());
        assert_eq!(x.label(), "* XUNKNOWN");
        assert_eq!(r("* 12 FETCH (FLAGS (\\Seen))\r\n").label(), "* FETCH");
        assert!(r("* 12 FETCH (FLAGS (\\Seen))\r\n").parsed().is_some());
        assert_eq!(r("+ abc\r\n").label(), "+");
        assert!(!format!("{:?}", r("* 1 FETCH (BODY[] {6}\r\ngeheim)\r\n")).contains("geheim"));
    }
}
