//! Parsen, Bauen, Sanitizing, Markdown, Zitate.
//!
//! M04: Mails für die Anzeige zerlegen ([`parse`]), Kopfzeilen dekodieren, Text mit Zitatebenen,
//! `format=flowed` und Links. M10: ausgehende Mails bauen ([`compose`]), Markdown → HTML,
//! Antworten und Weiterleiten. Keine I/O.

pub mod compose;
mod header;
mod parse;
mod text;

pub use header::{Mailbox, base_subject, decode_bytes, decode_text, fold, join_full, join_short};
pub use parse::{Attachment, Embedded, ParsedMail, is_encrypted, parse, sanitize_file_name};
pub use text::{Line, Segment, find_links, quoted_lines, segments, unflow};
