//! Rahmung: zerlegt den Bytestrom in vollständige IMAP-Einheiten.
//!
//! Eine Einheit endet mit CRLF, es sei denn, die Zeile endet mit einer Literal-Ankündigung
//! (`{n}`, `{n+}`, `~{n}`) – dann gehören die folgenden `n` Bytes und die nächste Zeile dazu.
//! Dieselbe Regel gilt für Server-Antworten und Client-Befehle (Testserver).

/// Obergrenze für eine einzelne Einheit (eine sehr große Mail als Literal).
pub const DEFAULT_MAX: usize = 256 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FrameError {
    #[error("{}", franko_core::i18n::trf(
        "Antwort größer als {n} Bytes",
        &[("n", &franko_core::i18n::number(*.0 as u64))]
    ))]
    TooLarge(usize),
    #[error("{}", franko_core::i18n::tr("ungültige Literal-Länge"))]
    BadLiteral,
}

/// Sammelt Bytes und gibt vollständige Einheiten heraus.
#[derive(Debug)]
pub struct Framer {
    buf: Vec<u8>,
    /// Bis hier ist der Puffer geprüft.
    cursor: usize,
    /// Noch ausstehende Literal-Bytes ab `cursor`.
    literal_left: usize,
    /// Zuletzt angekündigtes Literal ist synchronisierend (`{n}` ohne `+`) und noch unvollständig.
    sync_pending: bool,
    max: usize,
}

impl Default for Framer {
    fn default() -> Self {
        Self::with_max(DEFAULT_MAX)
    }
}

impl Framer {
    pub fn with_max(max: usize) -> Self {
        Self {
            buf: Vec::new(),
            cursor: 0,
            literal_left: 0,
            sync_pending: false,
            max,
        }
    }

    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    /// Anzahl gepufferter, noch nicht ausgegebener Bytes.
    pub fn buffered(&self) -> usize {
        self.buf.len()
    }

    /// Verwirft alles Gepufferte (nach STARTTLS darf nichts aus der Klartext-Phase übrig sein).
    pub fn clear(&mut self) {
        self.buf.clear();
        self.cursor = 0;
        self.literal_left = 0;
        self.sync_pending = false;
    }

    /// Nimmt alles Gepufferte heraus (nach `COMPRESS` ist es schon gepackt).
    pub fn take_rest(&mut self) -> Vec<u8> {
        let rest = std::mem::take(&mut self.buf);
        self.clear();
        rest
    }

    /// `true`, wenn die Gegenseite auf eine Fortsetzung (`+`) wartet, bevor sie das angekündigte
    /// Literal sendet. Wird beim Lesen zurückgesetzt.
    pub fn take_sync_request(&mut self) -> bool {
        std::mem::take(&mut self.sync_pending)
    }

    /// Nächste vollständige Einheit inklusive abschließendem CRLF.
    pub fn next_frame(&mut self) -> Result<Option<Vec<u8>>, FrameError> {
        loop {
            if self.literal_left > 0 {
                let available = self.buf.len() - self.cursor;
                if available < self.literal_left {
                    self.cursor += available;
                    self.literal_left -= available;
                    return Ok(None);
                }
                self.cursor += self.literal_left;
                self.literal_left = 0;
                self.sync_pending = false;
            }
            let Some(rel) = find_crlf(&self.buf[self.cursor..]) else {
                if self.buf.len() > self.max {
                    return Err(FrameError::TooLarge(self.max));
                }
                // Ein CR am Ende kann zu einem später kommenden LF gehören.
                self.cursor = self.buf.len().saturating_sub(1).max(self.cursor);
                return Ok(None);
            };
            let line_end = self.cursor + rel;
            match literal_announcement(&self.buf[..line_end])? {
                Some((n, sync)) => {
                    let end = (line_end + 2)
                        .checked_add(n)
                        .ok_or(FrameError::TooLarge(self.max))?;
                    if end > self.max {
                        return Err(FrameError::TooLarge(self.max));
                    }
                    self.cursor = line_end + 2;
                    self.literal_left = n;
                    self.sync_pending = sync && n > 0;
                    if n == 0 {
                        continue;
                    }
                }
                None => {
                    let frame: Vec<u8> = self.buf.drain(..line_end + 2).collect();
                    self.cursor = 0;
                    return Ok(Some(frame));
                }
            }
        }
    }
}

fn find_crlf(hay: &[u8]) -> Option<usize> {
    hay.windows(2).position(|w| w == b"\r\n")
}

/// Erkennt `{n}`, `{n+}`, `~{n}` am Zeilenende. Liefert Länge und ob synchronisierend.
fn literal_announcement(line: &[u8]) -> Result<Option<(usize, bool)>, FrameError> {
    let Some(inner) = line.strip_suffix(b"}") else {
        return Ok(None);
    };
    let (digits_end, sync) = match inner.strip_suffix(b"+") {
        Some(rest) => (rest.len(), false),
        None => (inner.len(), true),
    };
    let digits_start = inner[..digits_end]
        .iter()
        .rposition(|b| !b.is_ascii_digit())
        .map_or(0, |i| i + 1);
    if digits_start == 0 || inner[digits_start - 1] != b'{' || digits_start == digits_end {
        return Ok(None);
    }
    let digits = &inner[digits_start..digits_end];
    if digits.len() > 12 {
        return Err(FrameError::BadLiteral);
    }
    let n = std::str::from_utf8(digits)
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .ok_or(FrameError::BadLiteral)?;
    Ok(Some((n, sync)))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn frames(chunks: &[&[u8]]) -> Vec<Vec<u8>> {
        let mut f = Framer::default();
        let mut out = Vec::new();
        for c in chunks {
            f.push(c);
            while let Some(frame) = f.next_frame().unwrap() {
                out.push(frame);
            }
        }
        out
    }

    #[test]
    fn lines_split_across_reads() {
        let out = frames(&[
            b"* OK hel",
            b"lo\r",
            b"\n* CAPA",
            b"BILITY IMAP4rev1\r\nA1 OK done\r\n",
        ]);
        assert_eq!(
            out,
            vec![
                b"* OK hello\r\n".to_vec(),
                b"* CAPABILITY IMAP4rev1\r\n".to_vec(),
                b"A1 OK done\r\n".to_vec()
            ]
        );
    }

    #[test]
    fn literal_with_crlf_inside_stays_one_response() {
        let out = frames(&[
            b"* 1 FETCH (BODY[] {12}\r\nab\r\n\r\ncd\r\nef)\r\n",
            b"A1 OK\r\n",
        ]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0], b"* 1 FETCH (BODY[] {12}\r\nab\r\n\r\ncd\r\nef)\r\n");
    }

    #[test]
    fn literal_arriving_byte_by_byte() {
        let data = b"* 1 FETCH (BODY[] {5}\r\nx\r\nyz UID 4)\r\n";
        let mut f = Framer::default();
        let mut out = Vec::new();
        for b in data {
            f.push(&[*b]);
            if let Some(fr) = f.next_frame().unwrap() {
                out.push(fr);
            }
        }
        assert_eq!(out, vec![data.to_vec()]);
    }

    #[test]
    fn several_literals_plus_and_binary() {
        let out = frames(&[b"A LOGIN {1+}\r\nu {2}\r\npw ~{3}\r\n\x00\x01\x02\r\n"]);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn sync_literal_is_reported() {
        let mut f = Framer::default();
        f.push(b"A1 LOGIN {4}\r\n");
        assert_eq!(f.next_frame().unwrap(), None);
        assert!(f.take_sync_request());
        assert!(!f.take_sync_request());
        f.push(b"user {2+}\r\n");
        assert_eq!(f.next_frame().unwrap(), None);
        assert!(!f.take_sync_request());
        f.push(b"pw\r\n");
        assert_eq!(
            f.next_frame().unwrap().unwrap(),
            b"A1 LOGIN {4}\r\nuser {2+}\r\npw\r\n"
        );
    }

    #[test]
    fn braces_in_text_are_not_literals() {
        assert_eq!(frames(&[b"* OK {x}\r\n"]).len(), 1);
        assert_eq!(frames(&[b"* OK }\r\n"]).len(), 1);
        assert_eq!(frames(&[b"* OK {}\r\n"]).len(), 1);
        assert_eq!(
            frames(&[b"* OK {0}\r\n)\r\n"]),
            vec![b"* OK {0}\r\n)\r\n".to_vec()]
        );
    }

    #[test]
    fn oversized_responses_are_refused() {
        let mut f = Framer::with_max(16);
        f.push(b"* 1 FETCH {100}\r\n");
        assert_eq!(f.next_frame(), Err(FrameError::TooLarge(16)));
        let mut f = Framer::with_max(8);
        f.push(b"* OK aaaaaaaaaaaaaaaaaaaaaa");
        assert_eq!(f.next_frame(), Err(FrameError::TooLarge(8)));
        let mut f = Framer::default();
        f.push(b"* 1 FETCH {99999999999999999}\r\n");
        assert_eq!(f.next_frame(), Err(FrameError::BadLiteral));
    }
}
