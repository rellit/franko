//! Suche (M09): Suchsprache, Volltextindex (SQLite FTS5), Kriterien für die Server-Suche und
//! Hervorheben der Treffer.
//!
//! Indexiert wird gefaltet ([`franko_mime::fold`]: klein, ohne diakritische Zeichen, „ß“ als
//! „ss“, Unicode-Kompatibilitätszerlegung) – „Größe“, „GRÖSSE“ und „grosse“ finden einander, wie
//! beim Sortieren. Suchbegriffe werden genauso gefaltet und als Wortanfänge gesucht; Wortgruppen in
//! Anführungszeichen als zusammenhängende Wörter.

use std::ops::Range;

use rusqlite::params;

use crate::model::{Address, FolderId, ListQuery};
use crate::{Result, Store};

/// Wo ein Begriff stehen muss.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// Absender, Empfänger, Betreff oder Text.
    Any,
    /// `from:` – Name oder Adresse des Absenders.
    From,
    /// `to:` – Empfänger in An oder Cc.
    To,
    /// `subject:`
    Subject,
}

/// Ein Suchbegriff, wie eingegeben (ohne Anführungszeichen).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    pub field: Field,
    pub text: String,
    /// In Anführungszeichen: genau diese Wortgruppe.
    pub phrase: bool,
}

/// Eine zerlegte Sucheingabe. Was keine gültige Klausel ist, ist Freitext – nie ein Fehler.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    pub terms: Vec<Term>,
    /// `is:unread`
    pub unread: bool,
    /// `has:attachment`
    pub attachment: bool,
}

/// Ein Kriterium für `UID SEARCH` (die IMAP-Schicht baut daraus den Befehl).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Criterion {
    From(String),
    /// An oder Cc.
    To(String),
    Subject(String),
    /// Kopf und Text.
    Text(String),
    Unseen,
}

/// Ein Stück der Eingabe: Text ohne Anführungszeichen, ob etwas davon in Anführungszeichen
/// stand, und ein Schlüssel vor dem ersten Doppelpunkt (`from:`).
struct Piece {
    text: String,
    quoted: bool,
    key: Option<(String, String)>,
}

/// Zerlegt an Leerraum; `"…"` hält Wörter zusammen. Ein Anführungszeichen ohne Partner zählt
/// als gewöhnliches Zeichen.
fn pieces(input: &str) -> Vec<Piece> {
    let chars: Vec<char> = input.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        let mut text = String::new();
        let mut quoted = false;
        // Schlüssel nur aus dem Teil vor dem ersten Anführungszeichen.
        let mut key_part: Option<String> = None;
        while i < chars.len() && !chars[i].is_whitespace() {
            let close = (chars[i] == '"')
                .then(|| chars[i + 1..].iter().position(|c| *c == '"'))
                .flatten();
            match close {
                Some(len) => {
                    if key_part.is_none() {
                        key_part = Some(text.clone());
                    }
                    text.extend(&chars[i + 1..i + 1 + len]);
                    quoted = true;
                    i += len + 2;
                }
                None => {
                    text.push(chars[i]);
                    i += 1;
                }
            }
        }
        let head = key_part.as_deref().unwrap_or(&text);
        let key = head.split_once(':').and_then(|(k, _)| {
            (!k.is_empty() && k.chars().all(|c| c.is_ascii_alphabetic()))
                .then(|| (k.to_ascii_lowercase(), text[k.len() + 1..].to_owned()))
        });
        out.push(Piece { text, quoted, key });
    }
    out
}

impl Query {
    pub fn parse(input: &str) -> Self {
        let mut q = Query::default();
        for piece in pieces(input) {
            let clause = piece.key.as_ref().and_then(|(key, value)| {
                let value = value.trim();
                let field = match key.as_str() {
                    "from" => Field::From,
                    "to" => Field::To,
                    "subject" => Field::Subject,
                    "has" if !piece.quoted && value.eq_ignore_ascii_case("attachment") => {
                        q.attachment = true;
                        return Some(());
                    }
                    "is" if !piece.quoted && value.eq_ignore_ascii_case("unread") => {
                        q.unread = true;
                        return Some(());
                    }
                    _ => return None,
                };
                if words(&franko_mime::fold(value)).is_empty() {
                    return None;
                }
                q.terms.push(Term {
                    field,
                    text: value.to_owned(),
                    phrase: piece.quoted,
                });
                Some(())
            });
            if clause.is_none() {
                q.terms.push(Term {
                    field: Field::Any,
                    text: piece.text,
                    phrase: piece.quoted,
                });
            }
        }
        q
    }

    /// Nichts eingegeben (auch keine Klausel).
    pub fn is_empty(&self) -> bool {
        !self.unread && !self.attachment && !self.has_text()
    }

    /// Enthält Wörter, die der Index sucht.
    pub fn has_text(&self) -> bool {
        self.terms.iter().any(|t| !t.tokens().is_empty())
    }

    /// Ausdruck für `MATCH` im Volltextindex; `None` ohne Wörter.
    pub fn fts(&self) -> Option<String> {
        let parts: Vec<String> = self
            .terms
            .iter()
            .filter_map(|t| {
                let tokens = t.tokens();
                if tokens.is_empty() {
                    return None;
                }
                let column = match t.field {
                    Field::Any => "",
                    Field::From => "sender : ",
                    Field::To => "recipients : ",
                    Field::Subject => "subject : ",
                };
                // Wörter sind gefaltet und bestehen nur aus Buchstaben und Ziffern – nichts zu
                // maskieren. Ohne Anführungszeichen ist das letzte Wort ein Wortanfang.
                let star = if t.phrase { "" } else { "*" };
                Some(format!("{column}\"{}\"{star}", tokens.join(" ")))
            })
            .collect();
        (!parts.is_empty()).then(|| parts.join(" AND "))
    }

    /// Kriterien für die Server-Suche. `has:attachment` kennt IMAP nicht; das filtert der Cache.
    pub fn imap(&self) -> Vec<Criterion> {
        let mut out: Vec<Criterion> = self
            .terms
            .iter()
            .filter(|t| !t.tokens().is_empty())
            .map(|t| {
                let text = t.text.clone();
                match t.field {
                    Field::Any => Criterion::Text(text),
                    Field::From => Criterion::From(text),
                    Field::To => Criterion::To(text),
                    Field::Subject => Criterion::Subject(text),
                }
            })
            .collect();
        if self.unread {
            out.push(Criterion::Unseen);
        }
        out
    }

    /// Gefaltete Wörter zum Hervorheben.
    pub fn needles(&self) -> Vec<String> {
        let mut out: Vec<String> = self.terms.iter().flat_map(Term::tokens).collect();
        out.sort();
        out.dedup();
        out
    }
}

impl Term {
    /// Gefaltete Wörter, wie der Index sie kennt.
    pub fn tokens(&self) -> Vec<String> {
        words(&franko_mime::fold(&self.text))
    }
}

/// Wörter eines gefalteten Textes: Folgen aus Buchstaben und Ziffern (wie der Tokenizer
/// `unicode61`).
fn words(folded: &str) -> Vec<String> {
    folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Byte-Bereiche in `text`, an denen ein Wort mit einem der (gefalteten) `needles` beginnt.
/// Sortiert und zusammengefasst.
pub fn highlight(text: &str, needles: &[String]) -> Vec<Range<usize>> {
    if needles.is_empty() || text.is_empty() {
        return Vec::new();
    }
    // Gefalteter Text und für jedes seiner Bytes das Zeichen im Original.
    let mut folded = String::with_capacity(text.len());
    let mut origin: Vec<Range<usize>> = Vec::with_capacity(text.len());
    let mut buf = [0u8; 4];
    for (i, ch) in text.char_indices() {
        let f = franko_mime::fold(ch.encode_utf8(&mut buf));
        origin.extend(std::iter::repeat_n(i..i + ch.len_utf8(), f.len()));
        folded.push_str(&f);
    }
    let mut hits: Vec<Range<usize>> = Vec::new();
    for needle in needles.iter().filter(|n| !n.is_empty()) {
        for (at, _) in folded.match_indices(needle.as_str()) {
            let word_start = folded[..at]
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_alphanumeric());
            if word_start {
                hits.push(origin[at].start..origin[at + needle.len() - 1].end);
            }
        }
    }
    hits.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(hits.len());
    for r in hits {
        match merged.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => merged.push(r),
        }
    }
    merged
}

/// Text eines Adressfelds für den Index: Namen und Adressen.
fn address_text(json: Option<&str>) -> String {
    let list: Vec<Address> = json
        .and_then(|j| serde_json::from_str(j).ok())
        .unwrap_or_default();
    list.iter()
        .map(|a| {
            let name = a
                .name
                .as_deref()
                .map(franko_mime::decode_text)
                .unwrap_or_default();
            format!("{name} {}", a.email().unwrap_or_default())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Ein Eintrag, der in den Index soll.
struct Pending {
    id: i64,
    subject: Option<String>,
    from: Option<String>,
    to: Option<String>,
    cc: Option<String>,
    body: Option<String>,
}

/// Zeile des Index; `with_body`: Text aufgenommen (oder bewusst ausgelassen).
struct Row {
    id: i64,
    sender: String,
    recipients: String,
    subject: String,
    body: String,
    with_body: bool,
}

impl Store {
    /// Nimmt bis zu `limit` Mails in den Suchindex auf (Kopf sofort, Text, sobald der Inhalt im
    /// Cache liegt; verschlüsselte Inhalte nie). Liefert die Zahl; 0 heißt: nichts mehr zu tun.
    /// Läuft im Hintergrund in kleinen Schritten, die Datenbank ist nur kurz belegt.
    pub fn index_pending(&self, limit: usize) -> Result<usize> {
        let todo: Vec<Pending> = {
            let conn = self.conn();
            let mut q = conn.prepare_cached(
                "SELECT id, subject_text, from_, to_, cc, body FROM messages \
                 WHERE indexed = 0 OR (indexed = 1 AND body IS NOT NULL) LIMIT ?1",
            )?;
            q.query_map([limit as i64], |r| {
                Ok(Pending {
                    id: r.get(0)?,
                    subject: r.get(1)?,
                    from: r.get(2)?,
                    to: r.get(3)?,
                    cc: r.get(4)?,
                    body: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?
        };
        if todo.is_empty() {
            return Ok(0);
        }
        let mut rows = Vec::with_capacity(todo.len());
        for p in todo {
            let raw = match &p.body {
                Some(hash) => self.blobs.get(hash)?,
                None => None,
            };
            let body = match &raw {
                Some(raw) if !franko_mime::is_encrypted(raw) => franko_mime::parse(raw)
                    .text
                    .iter()
                    .map(|l| l.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => String::new(),
            };
            rows.push(Row {
                id: p.id,
                sender: franko_mime::fold(&address_text(p.from.as_deref())),
                recipients: franko_mime::fold(&format!(
                    "{} {}",
                    address_text(p.to.as_deref()),
                    address_text(p.cc.as_deref())
                )),
                subject: franko_mime::fold(p.subject.as_deref().unwrap_or_default()),
                body: franko_mime::fold(&body),
                with_body: raw.is_some(),
            });
        }
        let n = rows.len();
        self.tx(|tx| {
            let mut mark = tx.prepare_cached("UPDATE messages SET indexed = ?2 WHERE id = ?1")?;
            let mut drop = tx.prepare_cached("DELETE FROM search WHERE rowid = ?1")?;
            let mut add = tx.prepare_cached(
                "INSERT INTO search (rowid, sender, recipients, subject, body) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for r in &rows {
                // Inzwischen gelöscht: nichts eintragen.
                if mark.execute(params![r.id, if r.with_body { 2 } else { 1 }])? == 0 {
                    continue;
                }
                drop.execute([r.id])?;
                add.execute(params![r.id, r.sender, r.recipients, r.subject, r.body])?;
            }
            Ok(())
        })?;
        Ok(n)
    }

    /// Treffer in den Ordnern, in Listenreihenfolge. Leere Suche: alle Mails (wie
    /// [`Store::message_ids`]).
    pub fn search(
        &self,
        folders: &[FolderId],
        query: &Query,
        mut list: ListQuery,
    ) -> Result<Vec<i64>> {
        list.unread |= query.unread;
        list.attachments |= query.attachment;
        match query.fts() {
            None => self.message_ids(folders, list),
            Some(expr) => self.list_ids(
                folders,
                list,
                " AND id IN (SELECT rowid FROM search WHERE search MATCH ?1)",
                &[&expr],
            ),
        }
    }

    /// Wie [`Store::search`], dazu die Treffer der Server-Suche (`extra`, Mail-IDs), sofern sie
    /// in `folders` liegen und zu den Filtern passen – alles in der Sortierung der Liste.
    pub fn search_including(
        &self,
        folders: &[FolderId],
        query: &Query,
        mut list: ListQuery,
        extra: &[i64],
    ) -> Result<Vec<i64>> {
        let Some(expr) = query.fts().filter(|_| !extra.is_empty()) else {
            return self.search(folders, query, list);
        };
        list.unread |= query.unread;
        list.attachments |= query.attachment;
        // Nur Zahlen: sicher als Literal.
        let ids = extra
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",");
        self.list_ids(
            folders,
            list,
            &format!(
                " AND (id IN (SELECT rowid FROM search WHERE search MATCH ?1) OR id IN ({ids}))"
            ),
            &[&expr],
        )
    }

    /// IDs der Mails mit diesen UIDs (Treffer der Server-Suche), unbekannte fehlen.
    pub fn ids_for_uids(&self, folder: FolderId, uids: &[u32]) -> Result<Vec<i64>> {
        let conn = self.conn();
        let mut q =
            conn.prepare_cached("SELECT id FROM messages WHERE folder = ?1 AND uid = ?2")?;
        let mut out = Vec::with_capacity(uids.len());
        for uid in uids {
            let mut rows = q.query(params![folder.0, uid])?;
            if let Some(row) = rows.next()? {
                out.push(row.get(0)?);
            }
        }
        Ok(out)
    }

    /// Ordner, in denen Mails ohne geladenen Inhalt liegen: Dort lohnt die Server-Suche.
    pub fn folders_missing_bodies(&self, folders: &[FolderId]) -> Result<Vec<FolderId>> {
        let conn = self.conn();
        let mut q = conn.prepare_cached(
            "SELECT 1 FROM messages WHERE folder = ?1 AND body IS NULL AND deleted = 0 LIMIT 1",
        )?;
        let mut out = Vec::new();
        for f in folders {
            if q.exists([f.0])? {
                out.push(*f);
            }
        }
        Ok(out)
    }

    /// Wie viele Mails noch nicht (vollständig) im Index sind.
    pub fn index_backlog(&self) -> Result<i64> {
        Ok(self.conn().query_row(
            "SELECT count(*) FROM messages WHERE indexed = 0 OR (indexed = 1 AND body IS NOT NULL)",
            [],
            |r| r.get(0),
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(field: Field, text: &str, phrase: bool) -> Term {
        Term {
            field,
            text: text.into(),
            phrase,
        }
    }

    #[test]
    fn each_clause_of_the_search_language() {
        let q = Query::parse("from:anna");
        assert_eq!(q.terms, [term(Field::From, "anna", false)]);
        assert_eq!(q.fts().unwrap(), "sender : \"anna\"*");
        assert_eq!(q.imap(), [Criterion::From("anna".into())]);

        let q = Query::parse("to:team@beispiel.de");
        assert_eq!(q.terms, [term(Field::To, "team@beispiel.de", false)]);
        assert_eq!(q.fts().unwrap(), "recipients : \"team beispiel de\"*");
        assert_eq!(q.imap(), [Criterion::To("team@beispiel.de".into())]);

        let q = Query::parse("subject:Rechnung");
        assert_eq!(q.fts().unwrap(), "subject : \"rechnung\"*");
        assert_eq!(q.imap(), [Criterion::Subject("Rechnung".into())]);

        let q = Query::parse("has:attachment");
        assert!(q.attachment && q.terms.is_empty() && !q.is_empty());
        assert_eq!(q.fts(), None);
        assert!(q.imap().is_empty(), "filtert der Cache");

        let q = Query::parse("is:unread");
        assert!(q.unread && q.terms.is_empty());
        assert_eq!(q.imap(), [Criterion::Unseen]);

        let q = Query::parse("\"Angebot 2027\"");
        assert_eq!(q.terms, [term(Field::Any, "Angebot 2027", true)]);
        assert_eq!(q.fts().unwrap(), "\"angebot 2027\"");
        assert_eq!(q.imap(), [Criterion::Text("Angebot 2027".into())]);

        let q = Query::parse("Rechnung März");
        assert_eq!(q.fts().unwrap(), "\"rechnung\"* AND \"marz\"*");
    }

    #[test]
    fn clauses_combine_and_ignore_case_of_keys() {
        let q = Query::parse("FROM:anna Subject:\"Angebot 2027\" has:Attachment IS:UNREAD wort");
        assert_eq!(
            q.terms,
            [
                term(Field::From, "anna", false),
                term(Field::Subject, "Angebot 2027", true),
                term(Field::Any, "wort", false),
            ]
        );
        assert!(q.attachment && q.unread);
        assert_eq!(
            q.fts().unwrap(),
            "sender : \"anna\"* AND subject : \"angebot 2027\" AND \"wort\"*"
        );
    }

    #[test]
    fn invalid_input_is_free_text() {
        // Unbekannter Schlüssel, leerer Wert, falscher Wert, Anführungszeichen ohne Partner,
        // nur Satzzeichen.
        let q = Query::parse("foo:bar from: has:pdf is:read \"offen -");
        assert_eq!(
            q.terms,
            [
                term(Field::Any, "foo:bar", false),
                term(Field::Any, "from:", false),
                term(Field::Any, "has:pdf", false),
                term(Field::Any, "is:read", false),
                term(Field::Any, "\"offen", false),
                term(Field::Any, "-", false),
            ]
        );
        assert!(!q.attachment && !q.unread);
        assert_eq!(
            q.fts().unwrap(),
            "\"foo bar\"* AND \"from\"* AND \"has pdf\"* AND \"is read\"* AND \"offen\"*"
        );
        // Was nur aus Zeichen ohne Wörter besteht, sucht nichts – und ist kein Fehler.
        let q = Query::parse("- \"\" :::");
        assert!(q.is_empty());
        assert_eq!(q.fts(), None);
        assert!(Query::parse("   ").is_empty());
        // Ein Schlüssel muss aus Buchstaben bestehen; 12:30 ist Text.
        assert_eq!(
            Query::parse("12:30").terms,
            [term(Field::Any, "12:30", false)]
        );
    }

    #[test]
    fn case_and_unicode_are_folded() {
        // Groß/klein, Umlaute, ß, zusammengesetzte Zeichen (NFD) und Ligaturen.
        assert_eq!(Query::parse("GRÖẞE").fts(), Query::parse("grösse").fts());
        assert_eq!(
            Query::parse("Gro\u{308}sse").fts(),
            Query::parse("größe").fts()
        );
        assert_eq!(Query::parse("ﬁnanzen").fts().unwrap(), "\"finanzen\"*");
        assert_eq!(Query::parse("Ελλάδα").fts().unwrap(), "\"ελλαδα\"*");
        assert_eq!(Query::parse("東京").fts().unwrap(), "\"東京\"*");
        // Server-Kriterien bleiben wie eingegeben.
        assert_eq!(
            Query::parse("Größe").imap(),
            [Criterion::Text("Größe".into())]
        );
    }

    #[test]
    fn highlight_maps_folded_matches_back() {
        let needles = Query::parse("größe angebot").needles();
        let text = "Die GRÖSSE vom Angebot, nicht Sonderangebot";
        let hits: Vec<&str> = highlight(text, &needles)
            .into_iter()
            .map(|r| &text[r])
            .collect();
        assert_eq!(hits, ["GRÖSSE", "Angebot"], "nur Wortanfänge");
        // Zusammengesetzt geschrieben (u + Trema) und ß im Original.
        let text = "Gru\u{308}ße";
        let r = highlight(text, &Query::parse("grusse").needles());
        assert_eq!(r, vec![0..text.len()]);
        // Vorsilbe: Wortanfang wird markiert.
        let r = highlight("Rechnungen", &Query::parse("rech").needles());
        assert_eq!(r, vec![0..4]);
        assert!(highlight("nichts", &[]).is_empty());
    }
}
