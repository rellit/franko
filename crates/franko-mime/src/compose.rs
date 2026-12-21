//! Ausgehende Mails (M10): MIME-Aufbau mit `lettre` (nur der Builder), Markdown → HTML mit
//! `pulldown-cmark`, `format=flowed` für Text, Antworten und Weiterleiten.
//!
//! Alles hier ist reine Logik ohne Netz; versendet wird mit `franko-smtp`.

use std::time::{Duration, SystemTime};

use franko_core::i18n::{tr, trf};
use lettre::message::header::{ContentDisposition, ContentTransferEncoding, ContentType};
use lettre::message::{Attachment, Body, Mailbox as LMailbox, Message, MultiPart, SinglePart};
use pulldown_cmark::{CowStr, Event, LinkType, Options, Parser, Tag, TagEnd};

use crate::header::{Mailbox, base_subject, fold};
use crate::parse::ParsedMail;
use crate::text::{Line, find_links};

/// Wie der Text verschickt wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BodyKind {
    /// `text/plain; format=flowed`.
    Plain,
    /// Markdown: `multipart/alternative` aus Text (der Markdown-Quelltext) und HTML.
    #[default]
    Markdown,
    /// Formatiert (M16): `multipart/alternative` aus Text und [`Outgoing::html`]; mit Bildern
    /// steht das HTML mit ihnen in `multipart/related`.
    Html,
}

/// Ein eingebettetes Bild (`Content-ID`, auf die das HTML mit `cid:` verweist).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Related {
    /// Ohne spitze Klammern.
    pub content_id: String,
    pub name: String,
    pub mime: String,
    pub data: Vec<u8>,
}

/// Ein Anhang einer ausgehenden Mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutAttachment {
    pub name: String,
    /// z. B. `application/pdf`; `message/rfc822` für eine als Anhang weitergeleitete Mail.
    pub mime: String,
    pub data: Vec<u8>,
}

/// Eine ausgehende Mail, wie das Verfassen-Fenster sie liefert.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Outgoing {
    pub from: Mailbox,
    pub reply_to: Option<String>,
    pub to: Vec<Mailbox>,
    pub cc: Vec<Mailbox>,
    pub bcc: Vec<Mailbox>,
    pub subject: String,
    pub text: String,
    pub kind: BodyKind,
    /// HTML-Teil bei [`BodyKind::Html`].
    pub html: String,
    /// Eingebettete Bilder bei [`BodyKind::Html`].
    pub related: Vec<Related>,
    pub attachments: Vec<OutAttachment>,
    /// Mit spitzen Klammern, siehe [`message_id`].
    pub message_id: String,
    /// Unix-Sekunden.
    pub date: i64,
    /// Message-IDs ohne spitze Klammern (wie [`ParsedMail`] sie liefert).
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
}

/// Wofür die Mail gebaut wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Für den Versand: ohne `Bcc`-Kopfzeile.
    Send,
    /// Kopie für „Gesendet“: mit `Bcc`, damit man sieht, wer sie verdeckt bekam.
    Copy,
    /// Entwurf: mit `Bcc`, Empfänger dürfen fehlen.
    Draft,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ComposeError {
    #[error("{}", trf("„{address}“ ist keine gültige Adresse", &[("address", .0)]))]
    Address(String),
    #[error("{}", tr("Die Mail hat keinen Empfänger"))]
    NoRecipient,
    #[error("{}", trf("Die Mail ließ sich nicht bauen: {error}", &[("error", .0)]))]
    Build(String),
    #[error("{}", trf("Ein Bild ließ sich nicht einbetten: {error}", &[("error", .0)]))]
    Image(String),
}

/// Umschlag für SMTP: Absender und alle Empfänger (An, Cc, Bcc), ohne Doppelte.
pub fn envelope(mail: &Outgoing) -> Result<(String, Vec<String>), ComposeError> {
    let from = address(&mail.from)?.to_string();
    let mut rcpts: Vec<String> = Vec::new();
    for m in mail.to.iter().chain(&mail.cc).chain(&mail.bcc) {
        let a = address(m)?.to_string();
        if !rcpts.iter().any(|r| r.eq_ignore_ascii_case(&a)) {
            rcpts.push(a);
        }
    }
    if rcpts.is_empty() {
        return Err(ComposeError::NoRecipient);
    }
    Ok((from, rcpts))
}

/// Baut die Mail (Zeilenenden CRLF, nur 7-Bit-Zeichen).
pub fn build(mail: &Outgoing, purpose: Purpose) -> Result<Vec<u8>, ComposeError> {
    let from_addr = address(&mail.from)?;
    let mut b = Message::builder()
        .from(mailbox(&mail.from)?)
        .subject(mail.subject.clone())
        .date(SystemTime::UNIX_EPOCH + Duration::from_secs(mail.date.max(0) as u64))
        .message_id(Some(mail.message_id.clone()));
    if let Some(r) = mail.reply_to.as_deref().filter(|r| !r.trim().is_empty()) {
        let r = r
            .trim()
            .parse::<lettre::Address>()
            .map_err(|_| ComposeError::Address(r.to_owned()))?;
        b = b.reply_to(LMailbox::new(None, r));
    }
    for m in &mail.to {
        b = b.to(mailbox(m)?);
    }
    for m in &mail.cc {
        b = b.cc(mailbox(m)?);
    }
    for m in &mail.bcc {
        b = b.bcc(mailbox(m)?);
    }
    if let Some(id) = &mail.in_reply_to {
        b = b.in_reply_to(format!("<{id}>"));
    }
    if !mail.references.is_empty() {
        let refs: Vec<String> = trimmed_references(&mail.references)
            .iter()
            .map(|r| format!("<{r}>"))
            .collect();
        b = b.references(refs.join(" "));
    }
    if purpose != Purpose::Send {
        b = b.keep_bcc();
    }
    // Ein Entwurf darf ohne Empfänger sein; der Umschlag wird nie benutzt.
    let rcpts: Vec<lettre::Address> = mail
        .to
        .iter()
        .chain(&mail.cc)
        .chain(&mail.bcc)
        .map(address)
        .collect::<Result<_, _>>()?;
    let rcpts = match (purpose, rcpts.is_empty()) {
        (Purpose::Draft, true) => vec![from_addr.clone()],
        (_, true) => return Err(ComposeError::NoRecipient),
        (_, false) => rcpts,
    };
    let env = lettre::address::Envelope::new(Some(from_addr), rcpts)
        .map_err(|e| ComposeError::Build(e.to_string()))?;
    b = b.envelope(env);

    let text = text_part(&mail.text)?;
    let content = match mail.kind {
        BodyKind::Plain => Content::Single(text),
        BodyKind::Markdown => Content::Multi(
            MultiPart::alternative()
                .singlepart(text)
                .singlepart(SinglePart::html(markdown_html(&mail.text))),
        ),
        BodyKind::Html => {
            let html = SinglePart::html(mail.html.clone());
            let alternative = MultiPart::alternative().singlepart(text);
            if mail.related.is_empty() {
                Content::Multi(alternative.singlepart(html))
            } else {
                let mut related = MultiPart::related().singlepart(html);
                for r in &mail.related {
                    let ct = ContentType::parse(&r.mime)
                        .map_err(|e| ComposeError::Build(e.to_string()))?;
                    related = related.singlepart(
                        Attachment::new_inline_with_name(r.content_id.clone(), r.name.clone())
                            .body(r.data.clone(), ct),
                    );
                }
                Content::Multi(alternative.multipart(related))
            }
        }
    };
    let message = if mail.attachments.is_empty() {
        match content {
            Content::Single(part) => b.singlepart(part),
            Content::Multi(part) => b.multipart(part),
        }
    } else {
        let mut mixed = match content {
            Content::Single(part) => MultiPart::mixed().singlepart(part),
            Content::Multi(part) => MultiPart::mixed().multipart(part),
        };
        for a in &mail.attachments {
            mixed = mixed.singlepart(attachment(a)?);
        }
        b.multipart(mixed)
    }
    .map_err(|e| ComposeError::Build(e.to_string()))?;
    Ok(message.formatted())
}

enum Content {
    Single(SinglePart),
    Multi(MultiPart),
}

fn address(m: &Mailbox) -> Result<lettre::Address, ComposeError> {
    let email = m.email.as_deref().unwrap_or("").trim();
    email
        .parse::<lettre::Address>()
        .map_err(|_| ComposeError::Address(email.to_owned()))
}

fn mailbox(m: &Mailbox) -> Result<LMailbox, ComposeError> {
    let name = m
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_owned);
    Ok(LMailbox::new(name, address(m)?))
}

fn text_part(text: &str) -> Result<SinglePart, ComposeError> {
    let ct = ContentType::parse("text/plain; charset=utf-8; format=flowed")
        .map_err(|e| ComposeError::Build(e.to_string()))?;
    Ok(SinglePart::builder()
        .header(ct)
        .body(Body::new(flowed(text))))
}

fn attachment(a: &OutAttachment) -> Result<SinglePart, ComposeError> {
    let mime = if a.mime.trim().is_empty() {
        "application/octet-stream"
    } else {
        a.mime.trim()
    };
    let ct = ContentType::parse(mime)
        .or_else(|_| ContentType::parse("application/octet-stream"))
        .map_err(|e| ComposeError::Build(e.to_string()))?;
    let name = if a.name.trim().is_empty() {
        "Anhang"
    } else {
        a.name.trim()
    };
    // Eine eingebettete Mail darf nur 7bit/8bit/binary sein (RFC 2046, 5.2.1); geht 7bit nicht,
    // bleibt Base64 – das lesen alle verbreiteten Programme.
    let body = if mime.eq_ignore_ascii_case("message/rfc822") {
        Body::new_with_encoding(a.data.clone(), ContentTransferEncoding::SevenBit)
            .unwrap_or_else(Body::new)
    } else {
        Body::new(a.data.clone())
    };
    Ok(SinglePart::builder()
        .header(ct)
        .header(ContentDisposition::attachment(name))
        .body(body))
}

/// Höchstens 20 Verweise: der erste (Anfang der Konversation) und die letzten 19.
fn trimmed_references(refs: &[String]) -> Vec<String> {
    if refs.len() <= 20 {
        return refs.to_vec();
    }
    let mut out = vec![refs[0].clone()];
    out.extend(refs[refs.len() - 19..].iter().cloned());
    out
}

/// Neue Message-ID `<eindeutig@domain>`; die Domain stammt aus der Absenderadresse (nie der
/// Rechnername).
pub fn message_id(from: &str, unique: &str) -> String {
    let domain = from
        .rsplit_once('@')
        .map(|(_, d)| d.trim())
        .filter(|d| !d.is_empty())
        .unwrap_or("franko.invalid");
    format!("<{unique}@{domain}>")
}

// ------------------------------------------------------------------------------------------------
// Formatiert (M16)

/// Teile einer formatierten Mail.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RichBody {
    /// Textfassung (Links als „Text <Adresse>“).
    pub text: String,
    pub html: String,
    pub related: Vec<Related>,
}

/// Text, HTML und eingebettete Bilder aus einem formatierten Text. `image` liefert die Daten
/// einer Bilddatei des Entwurfs; Bilder werden verkleinert, gedreht und ohne Metadaten
/// eingebettet ([`crate::pictures::prepare`]). Fehlende Bilder fallen weg.
pub fn rich_body(
    doc: &franko_core::richtext::Document,
    image: &dyn Fn(i64) -> Option<Vec<u8>>,
    unique: &str,
) -> Result<RichBody, ComposeError> {
    use franko_core::richtext::Content as Block;
    // Breiteste Verwendung je Bild (ein Bild kann mehrfach im Text stehen).
    let mut widths: Vec<(i64, u32)> = Vec::new();
    for b in &doc.blocks {
        if let Block::Image { image, width, .. } = &b.content {
            match widths.iter_mut().find(|(i, _)| i == image) {
                Some((_, w)) => *w = (*w).max(*width),
                None => widths.push((*image, *width)),
            }
        }
    }
    let mut related = Vec::new();
    for (id, width) in widths {
        let Some(data) = image(id) else {
            continue;
        };
        let p = crate::pictures::prepare(&data, width).map_err(ComposeError::Image)?;
        let ext = if p.mime == "image/png" {
            "png"
        } else if p.mime == "image/gif" {
            "gif"
        } else {
            "jpg"
        };
        related.push((
            id,
            Related {
                content_id: format!("{id}.{unique}@franko"),
                name: format!("{}-{id}.{ext}", tr("Bild")),
                mime: p.mime,
                data: p.data,
            },
        ));
    }
    let cid = |i: i64| {
        related
            .iter()
            .find(|(id, _)| *id == i)
            .map(|(_, r)| r.content_id.clone())
    };
    let mut html = crate::rich::to_html(doc, &cid);
    let mut related: Vec<Related> = related.into_iter().map(|(_, r)| r).collect();
    // Bilder der Originale (Antwort auf HTML-Mails) gehen unverändert mit.
    for id in crate::rich::original_images(doc) {
        let Some(data) = image(id) else {
            continue;
        };
        let mime = crate::pictures::probe(&data)
            .map(|(m, _)| m)
            .unwrap_or_else(|| "application/octet-stream".to_owned());
        let content_id = format!("o{id}.{unique}@franko");
        html = html.replace(
            &format!("\"cid:{}{id}\"", crate::rich::ORIGINAL_IMAGE),
            &format!("\"cid:{content_id}\""),
        );
        related.push(Related {
            content_id,
            name: format!("{}-o{id}", tr("Bild")),
            mime,
            data,
        });
    }
    Ok(RichBody {
        text: doc.to_text(),
        html,
        related,
    })
}

// ------------------------------------------------------------------------------------------------
// Markdown

/// Markdown → HTML-Dokument für den HTML-Teil. Kein externes Material: Bilder werden zu Links,
/// HTML im Text bleibt Text, Links nur mit `http`, `https` und `mailto`. Ein einfacher
/// Zeilenumbruch bleibt ein Umbruch (wie man es beim Mailschreiben erwartet).
pub fn markdown_html(source: &str) -> String {
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES;
    let mut events: Vec<Event<'_>> = Vec::new();
    // Je offenem Link/Bild: wurde ein `<a>` geöffnet?
    let mut links: Vec<bool> = Vec::new();
    let mut code = 0usize;
    for event in Parser::new_ext(source, options) {
        match event {
            Event::Html(s) | Event::InlineHtml(s) => events.push(Event::Text(s)),
            Event::Start(Tag::HtmlBlock) => events.push(Event::Start(Tag::Paragraph)),
            Event::End(TagEnd::HtmlBlock) => events.push(Event::End(TagEnd::Paragraph)),
            Event::SoftBreak => events.push(Event::HardBreak),
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            })
            | Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let ok = safe_url(&dest_url);
                if ok {
                    events.push(Event::Start(Tag::Link {
                        link_type,
                        dest_url,
                        title,
                        id,
                    }));
                }
                links.push(ok);
            }
            Event::End(TagEnd::Link | TagEnd::Image) => {
                if links.pop() == Some(true) {
                    events.push(Event::End(TagEnd::Link));
                }
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                code += 1;
                events.push(Event::Start(Tag::CodeBlock(kind)));
            }
            Event::End(TagEnd::CodeBlock) => {
                code = code.saturating_sub(1);
                events.push(Event::End(TagEnd::CodeBlock));
            }
            Event::Text(text) if links.is_empty() && code == 0 => autolink(text, &mut events),
            other => events.push(other),
        }
    }
    let mut body = String::new();
    pulldown_cmark::html::push_html(&mut body, events.into_iter());
    format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\">\n<style>\
         blockquote{{margin:0 0 0 0.8ex;border-left:2px solid #ccc;padding-left:1ex}}\
         pre{{white-space:pre-wrap}}</style></head>\n<body>\n{body}</body></html>\n"
    )
}

fn safe_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    ["http://", "https://", "mailto:"]
        .iter()
        .any(|s| lower.starts_with(s))
}

/// Webadressen im Text werden zu Links.
fn autolink<'a>(text: CowStr<'a>, out: &mut Vec<Event<'a>>) {
    let ranges = find_links(&text);
    if ranges.is_empty() {
        out.push(Event::Text(text));
        return;
    }
    let mut pos = 0;
    for r in ranges {
        if r.start > pos {
            out.push(Event::Text(CowStr::from(text[pos..r.start].to_owned())));
        }
        let url = text[r.clone()].to_owned();
        if safe_url(&url) {
            out.push(Event::Start(Tag::Link {
                link_type: LinkType::Autolink,
                dest_url: CowStr::from(url.clone()),
                title: CowStr::from(""),
                id: CowStr::from(""),
            }));
            out.push(Event::Text(CowStr::from(url)));
            out.push(Event::End(TagEnd::Link));
        } else {
            out.push(Event::Text(CowStr::from(url)));
        }
        pos = r.end;
    }
    if pos < text.len() {
        out.push(Event::Text(CowStr::from(text[pos..].to_owned())));
    }
}

// ------------------------------------------------------------------------------------------------
// format=flowed

/// Zeilenbreite für `format=flowed` (RFC 3676 empfiehlt höchstens 78).
const FLOW_WIDTH: usize = 76;

/// Text als `format=flowed` (RFC 3676, ohne `DelSp`): lange Zeilen werden an Leerzeichen
/// umbrochen (weiches Ende mit Leerzeichen), Leerzeichen am Zeilenende entfernt (harte Umbrüche),
/// Zeilen mit „ “, „>“ oder „From “ am Anfang bekommen ein Leerzeichen davor. Zitierte Zeilen
/// (`>`) bleiben, wie sie sind.
pub fn flowed(text: &str) -> String {
    let mut out = String::new();
    for raw in text.lines() {
        if raw == "-- " {
            out.push_str("-- \n");
            continue;
        }
        let line = raw.trim_end_matches([' ', '\t']);
        if line.starts_with('>') {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let mut rest = line;
        while let Some(cut) = break_at(rest) {
            stuffed(&rest[..cut], &mut out);
            out.push('\n');
            rest = &rest[cut..];
        }
        stuffed(rest, &mut out);
        out.push('\n');
    }
    out
}

/// Bytestelle nach dem Leerzeichen, an dem eine zu lange Zeile umbricht.
fn break_at(line: &str) -> Option<usize> {
    if line.chars().count() <= FLOW_WIDTH {
        return None;
    }
    let mut best = None;
    for (n, (i, c)) in line.char_indices().enumerate() {
        if c == ' ' && i > 0 {
            if n < FLOW_WIDTH || best.is_none() {
                best = Some(i + 1);
            }
            if n >= FLOW_WIDTH {
                break;
            }
        }
    }
    best.filter(|&b| b < line.len())
}

fn stuffed(piece: &str, out: &mut String) {
    if piece.starts_with(' ') || piece.starts_with('>') || piece.starts_with("From ") {
        out.push(' ');
    }
    out.push_str(piece);
}

// ------------------------------------------------------------------------------------------------
// Prüfungen, Antworten, Weiterleiten

/// Ist im eigenen Text (nicht im Zitat, nicht in der Signatur) von einem Anhang die Rede?
pub fn mentions_attachment(text: &str) -> bool {
    const WORDS: [&str; 6] = [
        "anhang",
        "angehangt",
        "anbei",
        "beigefugt",
        "attached",
        "attachment",
    ];
    text.lines()
        .take_while(|l| *l != "-- ")
        .filter(|l| !l.trim_start().starts_with('>'))
        .map(fold)
        .any(|l| WORDS.iter().any(|w| l.contains(w)))
}

/// Betreff einer Antwort: „Re: “ vor dem Betreff ohne frühere Präfixe.
pub fn reply_subject(subject: Option<&str>) -> String {
    format!("Re: {}", base_subject(subject.unwrap_or("")).trim())
}

/// Betreff einer Weiterleitung.
pub fn forward_subject(subject: Option<&str>) -> String {
    format!("Fwd: {}", base_subject(subject.unwrap_or("")).trim())
}

/// `In-Reply-To` und `References` einer Antwort auf `parent`.
pub fn reply_ids(parent: &ParsedMail) -> (Option<String>, Vec<String>) {
    let mut refs = parent.references.clone();
    if refs.is_empty()
        && let Some(first) = parent.in_reply_to.first()
    {
        refs.push(first.clone());
    }
    if let Some(id) = &parent.message_id
        && !refs.contains(id)
    {
        refs.push(id.clone());
    }
    (parent.message_id.clone(), refs)
}

fn email_of(m: &Mailbox) -> Option<&str> {
    m.email.as_deref().map(str::trim).filter(|e| !e.is_empty())
}

fn is_own(m: &Mailbox, own: &[String]) -> bool {
    email_of(m).is_some_and(|e| own.iter().any(|o| o.eq_ignore_ascii_case(e)))
}

/// Empfänger einer Antwort: An und Cc. `own` sind die eigenen Adressen (alle Identitäten).
/// Antwortadresse vor Absender; eine Antwort auf eine eigene Mail geht an deren Empfänger.
pub fn reply_recipients(
    parent: &ParsedMail,
    own: &[String],
    all: bool,
) -> (Vec<Mailbox>, Vec<Mailbox>) {
    let from_me = parent.from.iter().any(|m| is_own(m, own));
    let mut to: Vec<Mailbox> = if from_me {
        parent.to.clone()
    } else if !parent.reply_to.is_empty() {
        parent.reply_to.clone()
    } else {
        parent.from.clone()
    };
    let mut cc: Vec<Mailbox> = Vec::new();
    if all {
        let more: Vec<Mailbox> = if from_me {
            parent.cc.clone()
        } else {
            parent.to.iter().chain(&parent.cc).cloned().collect()
        };
        cc = more;
    }
    let mut seen: Vec<String> = Vec::new();
    let mut keep = |m: &Mailbox| {
        let Some(e) = email_of(m) else {
            return false;
        };
        let e = e.to_ascii_lowercase();
        if seen.contains(&e) {
            return false;
        }
        seen.push(e);
        true
    };
    to.retain(|m| keep(m));
    cc.retain(|m| !is_own(m, own) && keep(m));
    // Nur an sich selbst (Notiz an mich): dann bleibt man Empfänger.
    if to.is_empty() && !from_me {
        to = parent.from.clone();
    }
    (to, cc)
}

/// Identität, an die die Mail ging (An, Cc, `Delivered-To`, `X-Original-To`).
pub fn pick_identity(parent: &ParsedMail, identities: &[String]) -> Option<usize> {
    let mut candidates: Vec<String> = parent
        .to
        .iter()
        .chain(&parent.cc)
        .filter_map(email_of)
        .map(str::to_owned)
        .collect();
    for (name, value) in &parent.headers {
        if name.eq_ignore_ascii_case("Delivered-To") || name.eq_ignore_ascii_case("X-Original-To") {
            candidates.push(
                value
                    .trim()
                    .trim_start_matches('<')
                    .trim_end_matches('>')
                    .to_owned(),
            );
        }
    }
    candidates.iter().find_map(|c| {
        identities
            .iter()
            .position(|i| i.trim().eq_ignore_ascii_case(c.trim()))
    })
}

/// Zitat: jede Zeile eine Ebene tiefer.
pub fn quote(lines: &[Line]) -> String {
    let mut out = String::new();
    let mut lines = lines.to_vec();
    while lines
        .last()
        .is_some_and(|l| l.text.trim().is_empty() && l.depth == 0)
    {
        lines.pop();
    }
    for l in &lines {
        out.push_str(&">".repeat(usize::from(l.depth) + 1));
        if !l.text.is_empty() {
            out.push(' ');
            out.push_str(&l.text);
        }
        out.push('\n');
    }
    out
}

/// Text einer Mail als einfache Zeilen (für das Weiterleiten im Text), Zitate mit `>`.
pub fn plain_lines(lines: &[Line]) -> String {
    let mut out = String::new();
    for l in lines {
        if l.depth > 0 {
            out.push_str(&">".repeat(usize::from(l.depth)));
            out.push(' ');
        }
        out.push_str(&l.text);
        out.push('\n');
    }
    out
}

/// Adressliste aus einem Eingabefeld („Name <a@b>, c@d“) – nur die Adressen, die sich lesen
/// lassen; der Rest kommt als Fehler zurück.
pub fn parse_recipient(input: &str) -> Result<Mailbox, String> {
    let input = input.trim().trim_end_matches([',', ';']).trim();
    if input.is_empty() {
        return Err(String::new());
    }
    let (name, email) = match (input.rfind('<'), input.rfind('>')) {
        (Some(open), Some(close)) if open < close => {
            let name = input[..open].trim().trim_matches('"').trim();
            (
                (!name.is_empty()).then(|| name.to_owned()),
                input[open + 1..close].trim(),
            )
        }
        _ => (None, input),
    };
    if email.parse::<lettre::Address>().is_err() {
        return Err(input.to_owned());
    }
    Ok(Mailbox {
        name,
        email: Some(email.to_owned()),
    })
}

#[cfg(test)]
mod tests;
