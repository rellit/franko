//! Parsen, Bauen, Sanitizing, Markdown, Zitate.
//!
//! M04: Mails für die Anzeige zerlegen ([`parse`]), Kopfzeilen dekodieren, Text mit Zitatebenen,
//! `format=flowed` und Links. Bauen, Bereinigen und Markdown folgen in M05 und M10. Keine I/O.

mod header;
mod parse;
mod text;

pub use header::{Mailbox, base_subject, decode_bytes, decode_text, fold, join_full, join_short};
pub use parse::{Attachment, Embedded, ParsedMail, is_encrypted, parse, sanitize_file_name};
pub use text::{Line, Segment, find_links, quoted_lines, segments, unflow};
