//! SMTP-Antworten lesen: `250-…` setzt fort, `250 …` beendet (RFC 5321, 4.2).

use franko_core::i18n::tr;

/// Eine vollständige Antwort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub code: u16,
    /// Text jeder Zeile ohne Code und Trennzeichen.
    pub lines: Vec<String>,
}

impl Reply {
    /// Alle Zeilen, mit Leerzeichen verbunden.
    pub fn text(&self) -> String {
        self.lines.join(" ")
    }
}

const MAX_LINE: usize = 64 * 1024;
const MAX_LINES: usize = 512;

#[derive(Debug, Default)]
pub(crate) struct ReplyReader {
    buf: Vec<u8>,
    pending: Vec<String>,
    pending_code: Option<u16>,
}

impl ReplyReader {
    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    pub fn buffered(&self) -> usize {
        self.buf.len()
    }

    pub fn next_reply(&mut self) -> Result<Option<Reply>, String> {
        loop {
            let Some(end) = self.buf.windows(2).position(|w| w == b"\r\n") else {
                if self.buf.len() > MAX_LINE {
                    return Err(tr("Antwortzeile zu lang").into());
                }
                return Ok(None);
            };
            let line: Vec<u8> = self.buf.drain(..end + 2).collect();
            let line = String::from_utf8_lossy(&line[..end]).into_owned();
            let code = line
                .get(..3)
                .filter(|c| c.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|c| c.parse::<u16>().ok())
                .ok_or_else(|| tr("Antwort ohne Code").to_owned())?;
            if self.pending_code.is_some_and(|p| p != code) {
                return Err(tr("wechselnder Antwortcode").into());
            }
            let sep = line.as_bytes().get(3).copied();
            self.pending
                .push(line.get(4..).unwrap_or_default().to_owned());
            if self.pending.len() > MAX_LINES {
                return Err(tr("Antwort zu lang").into());
            }
            match sep {
                Some(b'-') => self.pending_code = Some(code),
                Some(b' ') | None => {
                    self.pending_code = None;
                    return Ok(Some(Reply {
                        code,
                        lines: std::mem::take(&mut self.pending),
                    }));
                }
                Some(_) => return Err(tr("ungültiges Trennzeichen").into()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn multiline_reply_across_reads() {
        let mut r = ReplyReader::default();
        r.push(b"250-mail.example.org\r\n250-PIPE");
        assert_eq!(r.next_reply().unwrap(), None);
        r.push(b"LINING\r\n250 AUTH PLAIN LOGIN\r\n220 x\r\n");
        let reply = r.next_reply().unwrap().unwrap();
        assert_eq!(reply.code, 250);
        assert_eq!(
            reply.lines,
            vec!["mail.example.org", "PIPELINING", "AUTH PLAIN LOGIN"]
        );
        assert_eq!(r.next_reply().unwrap().unwrap().code, 220);
        r.push(b"334\r\n");
        assert_eq!(r.next_reply().unwrap().unwrap().text(), "");
    }

    #[test]
    fn broken_replies_are_errors() {
        let mut r = ReplyReader::default();
        r.push(b"hello\r\n");
        assert!(r.next_reply().is_err());
        let mut r = ReplyReader::default();
        r.push(b"250-a\r\n354 b\r\n");
        assert!(r.next_reply().is_err());
    }
}
