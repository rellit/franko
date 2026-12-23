//! Befehle schreiben: Atome, Quoting, Literale – und was davon ins Log darf.

/// Wie der Server Literale annimmt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiteralMode {
    /// Auf `+` warten (RFC 3501).
    Sync,
    /// `LITERAL+` (RFC 7888): nie warten.
    Plus,
    /// `LITERAL-`: bis 4096 Bytes nicht warten.
    Minus,
}

#[derive(Debug, Clone)]
enum Piece {
    Text(Vec<u8>),
    Literal(Vec<u8>),
    /// Ordnername in modifiziertem UTF-7; wie er hinausgeht, hängt von der Sitzung ab.
    Mailbox(String),
}

/// Ein IMAP-Befehl ohne Tag.
#[derive(Clone)]
pub struct Command {
    pieces: Vec<Piece>,
    log: String,
    sensitive: bool,
}

impl std::fmt::Debug for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Command({})", self.log_line())
    }
}

/// Ein Stück Text, nach dem der Schreiber auf `+` warten muss oder nicht.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Segment {
    pub bytes: Vec<u8>,
    pub wait_for_continuation: bool,
}

impl Command {
    /// Befehl mit Namen, z. B. `CAPABILITY` oder `UID FETCH`.
    pub fn new(name: &str) -> Self {
        Self {
            pieces: vec![Piece::Text(name.as_bytes().to_vec())],
            log: name.to_owned(),
            sensitive: false,
        }
    }

    /// Fügt Text unverändert an (mit Leerzeichen davor), z. B. eine Fetch-Liste.
    /// Nur für Syntax, nie für Nutzereingaben.
    pub fn raw(mut self, text: &str) -> Self {
        self.push_text(b" ");
        self.push_text(text.as_bytes());
        if !self.sensitive {
            self.log.push(' ');
            self.log.push_str(text);
        }
        self
    }

    /// Ordnername, wie ihn der Cache führt (modifiziertes UTF-7). Gilt in der Sitzung
    /// `UTF8=ACCEPT`, geht er als UTF-8 hinaus.
    pub fn mailbox(mut self, name: &str) -> Self {
        self.push_text(b" ");
        self.pieces.push(Piece::Mailbox(name.to_owned()));
        if !self.sensitive {
            self.log.push_str(" …");
        }
        self
    }

    /// Der Ordner, den dieser Befehl öffnet (`SELECT`, `EXAMINE`).
    pub(crate) fn opens(&self) -> Option<&str> {
        match self.pieces.as_slice() {
            [Piece::Text(name), Piece::Mailbox(folder), ..]
                if name == b"SELECT " || name == b"EXAMINE " =>
            {
                Some(folder)
            }
            _ => None,
        }
    }

    /// `astring`: Atom, wenn möglich, sonst Quoted-String oder Literal.
    pub fn astring(mut self, value: &str) -> Self {
        self.push_text(b" ");
        self.push_astring(value.as_bytes());
        if !self.sensitive {
            self.log.push_str(" …");
        }
        self
    }

    /// `string`: Quoted-String, wenn möglich, sonst Literal.
    pub fn string(mut self, value: &[u8]) -> Self {
        self.push_text(b" ");
        self.push_string(value);
        if !self.sensitive {
            self.log.push_str(" …");
        }
        self
    }

    /// Markiert den Befehl als vertraulich: Im Log steht nur der Name.
    pub fn sensitive(mut self) -> Self {
        self.sensitive = true;
        self.log = format!("{} ***", self.log.split(' ').next().unwrap_or_default());
        self
    }

    /// Was über diesen Befehl ins Log darf. Argumente erscheinen nie (Postfachnamen,
    /// Suchbegriffe und Zugangsdaten sind persönlich).
    pub fn log_line(&self) -> &str {
        &self.log
    }

    fn push_text(&mut self, bytes: &[u8]) {
        match self.pieces.last_mut() {
            Some(Piece::Text(t)) => t.extend_from_slice(bytes),
            _ => self.pieces.push(Piece::Text(bytes.to_vec())),
        }
    }

    fn push_astring(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() && bytes.iter().all(|b| is_astring_char(*b)) {
            self.push_text(bytes);
        } else {
            self.push_string(bytes);
        }
    }

    /// Setzt die Ordnernamen ein: als UTF-8 oder wie sie sind.
    fn resolve(self, utf8: bool) -> Vec<Piece> {
        let mut out = Command {
            pieces: Vec::with_capacity(self.pieces.len()),
            log: String::new(),
            sensitive: true,
        };
        for piece in self.pieces {
            match piece {
                Piece::Text(t) => out.push_text(&t),
                Piece::Literal(_) => out.pieces.push(piece),
                Piece::Mailbox(name) if utf8 => {
                    out.push_astring(franko_core::mailbox::decode_mutf7(&name).as_bytes());
                }
                Piece::Mailbox(name) => out.push_astring(name.as_bytes()),
            }
        }
        out.pieces
    }

    fn push_string(&mut self, bytes: &[u8]) {
        if bytes.iter().all(|b| is_quotable(*b)) {
            let mut q = Vec::with_capacity(bytes.len() + 2);
            q.push(b'"');
            for b in bytes {
                if *b == b'"' || *b == b'\\' {
                    q.push(b'\\');
                }
                q.push(*b);
            }
            q.push(b'"');
            self.push_text(&q);
        } else {
            self.pieces.push(Piece::Literal(bytes.to_vec()));
        }
    }

    /// Zerlegt den Befehl mit Tag in Stücke; nach jedem Stück mit `wait_for_continuation`
    /// wartet der Schreiber auf `+`.
    pub(crate) fn encode(self, tag: &str, mode: LiteralMode, utf8: bool) -> Vec<Segment> {
        let mut segments = Vec::new();
        let mut current = format!("{tag} ").into_bytes();
        for piece in self.resolve(utf8) {
            match piece {
                Piece::Mailbox(_) => {} // hat `resolve` ersetzt
                Piece::Text(t) => current.extend_from_slice(&t),
                Piece::Literal(data) => {
                    let non_sync = match mode {
                        LiteralMode::Plus => true,
                        LiteralMode::Minus => data.len() <= 4096,
                        LiteralMode::Sync => false,
                    };
                    let plus = if non_sync { "+" } else { "" };
                    current.extend_from_slice(format!("{{{}{plus}}}\r\n", data.len()).as_bytes());
                    if non_sync {
                        current.extend_from_slice(&data);
                    } else {
                        segments.push(Segment {
                            bytes: std::mem::take(&mut current),
                            wait_for_continuation: true,
                        });
                        current.extend_from_slice(&data);
                    }
                }
            }
        }
        current.extend_from_slice(b"\r\n");
        segments.push(Segment {
            bytes: current,
            wait_for_continuation: false,
        });
        segments
    }
}

/// ATOM-CHAR bzw. ASTRING-CHAR (RFC 3501): druckbares ASCII ohne atom-specials, `]` erlaubt.
fn is_astring_char(b: u8) -> bool {
    (0x21..0x7f).contains(&b)
        && !matches!(b, b'(' | b')' | b'{' | b' ' | b'%' | b'*' | b'"' | b'\\')
}

/// Darf in einem Quoted-String stehen (7-Bit, kein CR/LF/NUL).
fn is_quotable(b: u8) -> bool {
    (0x01..0x80).contains(&b) && b != b'\r' && b != b'\n'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire(cmd: &Command, mode: LiteralMode) -> Vec<(String, bool)> {
        cmd.clone()
            .encode("A1", mode, false)
            .into_iter()
            .map(|s| {
                (
                    String::from_utf8_lossy(&s.bytes).into_owned(),
                    s.wait_for_continuation,
                )
            })
            .collect()
    }

    #[test]
    fn atoms_quoted_and_literals() {
        let c = Command::new("LOGIN").astring("tim").astring("pa ss\"\\");
        assert_eq!(
            wire(&c, LiteralMode::Sync),
            vec![("A1 LOGIN tim \"pa ss\\\"\\\\\"\r\n".into(), false)]
        );
        let c = Command::new("LOGIN").astring("").astring("pässwort");
        assert_eq!(
            wire(&c, LiteralMode::Sync),
            vec![
                ("A1 LOGIN \"\" {9}\r\n".into(), true),
                ("pässwort\r\n".into(), false)
            ]
        );
        assert_eq!(
            wire(&c, LiteralMode::Plus),
            vec![("A1 LOGIN \"\" {9+}\r\npässwort\r\n".into(), false)]
        );
    }

    #[test]
    fn folder_names_follow_the_session() {
        let c = Command::new("EXAMINE")
            .mailbox("Entw&APw-rfe")
            .raw("(CONDSTORE)");
        assert_eq!(c.opens(), Some("Entw&APw-rfe"));
        assert_eq!(c.log_line(), "EXAMINE … (CONDSTORE)");
        let line = |utf8| {
            let mut s = c.clone().encode("A1", LiteralMode::Plus, utf8);
            String::from_utf8(s.remove(0).bytes).unwrap()
        };
        assert_eq!(line(false), "A1 EXAMINE Entw&APw-rfe (CONDSTORE)\r\n");
        assert_eq!(
            line(true),
            "A1 EXAMINE {9+}\r\nEntwürfe (CONDSTORE)\r\n",
            "UTF-8 als Literal"
        );
        assert_eq!(Command::new("DELETE").mailbox("Alt").opens(), None);
    }

    #[test]
    fn literal_minus_limit() {
        let big = "x\n".repeat(2100);
        let c = Command::new("APPEND").string(big.as_bytes());
        assert!(wire(&c, LiteralMode::Minus)[0].1);
        let c = Command::new("APPEND").string(b"a\r\nb");
        assert!(!wire(&c, LiteralMode::Minus)[0].1);
    }

    #[test]
    fn log_line_hides_arguments() {
        let c = Command::new("SELECT").astring("Privat/Bank");
        assert_eq!(c.log_line(), "SELECT …");
        let c = Command::new("LOGIN")
            .astring("tim@example.org")
            .astring("geheim")
            .sensitive();
        assert_eq!(c.log_line(), "LOGIN ***");
        assert!(!format!("{c:?}").contains("geheim"));
        let c = Command::new("UID FETCH").raw("1:* (FLAGS)");
        assert_eq!(c.log_line(), "UID FETCH 1:* (FLAGS)");
    }
}
