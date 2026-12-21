//! Formatierter Text als HTML (M16, ADR 0021): Ausgabe für Versand und Entwürfe, Einlesen eigener
//! Entwürfe, eingefügten HTMLs (bereinigt) und Markdown-Entwürfen aus 0.9.
//!
//! Die Ausgabe ist eine kleine Teilmenge mit Inline-Styles: `<div>` je Zeile (leere Zeilen als
//! `<div><br></div>`, wie die meisten Mailprogramme), `<h2>`, `<ul>`/`<ol>`, `<blockquote>`,
//! `<b>`, `<i>`, `<u>`, `<s>`, `<a>`, `<img src="cid:…">`. Rollen (Signatur, Zitat) stehen als
//! Klasse am Block, Originale zwischen Kommentar-Marken, damit Entwürfe verlustfrei
//! zurückkommen.

use std::collections::{HashMap, HashSet};

use franko_core::richtext::{
    Block, Content, Document, Kind, Role, Run, Style, clamp_width, default_width,
};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use crate::text::find_links;

/// Marken um ein Original (Antwort auf eine HTML-Mail).
pub const ORIGINAL_START: &str = "<!--franko-original-->";
pub const ORIGINAL_END: &str = "<!--/franko-original-->";

/// Kennzeichen eigener HTML-Teile (Entwürfe ab M16; die aus 0.9 kamen aus Markdown).
pub const GENERATOR: &str = "<meta name=\"generator\" content=\"Franko\">";

/// Platzhalter-Content-ID für ein Bild des Originals, das als Datei im Entwurf liegt:
/// `cid:franko-file-<Dateinummer>`. Beim Senden wird daraus eine echte Content-ID.
pub const ORIGINAL_IMAGE: &str = "franko-file-";

const QUOTE_STYLE: &str = "margin:0 0 0 0.8ex;border-left:2px solid #ccc;padding-left:1ex";
const LIST_STYLE: &str = "margin:0;padding-left:1.5em";
const SIGNATURE_CLASS: &str = "franko-signature";
const CITATION_CLASS: &str = "franko-citation";

/// Ein Bild, auf das das HTML verweist (`cid:`, `data:`), wie es im Entwurf liegt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageRef {
    pub image: i64,
    pub natural: (u32, u32),
}

// ------------------------------------------------------------------------------------------------
// Ausgabe

/// HTML-Dokument für den HTML-Teil. `cid` liefert die Content-ID je Bild (ohne spitze
/// Klammern); Bilder ohne Content-ID fallen weg.
pub fn to_html(doc: &Document, cid: &dyn Fn(i64) -> Option<String>) -> String {
    format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\">{GENERATOR}</head>\n<body>\n{}</body></html>\n",
        body_html(doc, cid)
    )
}

/// Stammt das HTML aus [`to_html`] (Entwurf ab M16)?
pub fn is_own_html(html: &str) -> bool {
    html.contains(GENERATOR)
}

/// Dateinummern der Bilder, auf die Originale per [`ORIGINAL_IMAGE`] verweisen.
pub fn original_images(doc: &Document) -> Vec<i64> {
    let mut out = Vec::new();
    for b in &doc.blocks {
        if let Content::Original { html, .. } = &b.content {
            let pattern = format!("cid:{ORIGINAL_IMAGE}");
            for (at, _) in html.match_indices(&pattern) {
                let digits: String = html[at + pattern.len()..]
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                if let Ok(id) = digits.parse::<i64>()
                    && !out.contains(&id)
                {
                    out.push(id);
                }
            }
        }
    }
    out
}

/// Ersetzt in Originalen `cid:<alt>` durch Platzhalter; `files` liefert je Content-ID (ohne
/// spitze Klammern) die Dateinummer, unter der das Bild im Entwurf liegt.
pub fn adopt_original_images(doc: &mut Document, files: &mut dyn FnMut(&str) -> Option<i64>) {
    for b in &mut doc.blocks {
        if let Content::Original { html, .. } = &mut b.content {
            let mut out = String::with_capacity(html.len());
            let mut rest = html.as_str();
            while let Some(at) = rest.find("cid:") {
                out.push_str(&rest[..at + 4]);
                rest = &rest[at + 4..];
                let end = rest
                    .find(|c: char| c == '"' || c == '\'' || c == ')' || c.is_whitespace())
                    .unwrap_or(rest.len());
                let cid = rest[..end].trim_matches(['<', '>']);
                match files(cid) {
                    Some(id) => out.push_str(&format!("{ORIGINAL_IMAGE}{id}")),
                    None => out.push_str(&rest[..end]),
                }
                rest = &rest[end..];
            }
            out.push_str(rest);
            *html = out;
        }
    }
}

/// Nur der Inhalt (für die Zwischenablage).
pub fn body_html(doc: &Document, cid: &dyn Fn(i64) -> Option<String>) -> String {
    let mut w = Writer::default();
    for block in &doc.blocks {
        let class = class_of(block.role);
        match &block.content {
            Content::Text { kind, level, runs } => match kind {
                Kind::Bullet | Kind::Number => {
                    w.close_quote();
                    let tag = if *kind == Kind::Bullet { "ul" } else { "ol" };
                    w.list_item(tag, usize::from(*level), &class, &inline_html(runs));
                }
                Kind::Quote => {
                    w.close_lists(0);
                    if !w.quote {
                        w.out
                            .push_str(&format!("<blockquote style=\"{QUOTE_STYLE}\">"));
                        w.quote = true;
                    }
                    w.out
                        .push_str(&format!("<div{class}>{}</div>", inline_html(runs)));
                }
                Kind::Paragraph => {
                    w.close();
                    w.out
                        .push_str(&format!("<div{class}>{}</div>\n", inline_html(runs)));
                }
                Kind::Heading => {
                    w.close();
                    w.out
                        .push_str(&format!("<h2{class}>{}</h2>\n", inline_html(runs)));
                }
            },
            Content::Image {
                image,
                natural,
                width,
            } => {
                let Some(id) = cid(*image) else {
                    continue;
                };
                w.close();
                let height = scaled_height(*natural, *width);
                w.out.push_str(&format!(
                    "<div{class}><img src=\"cid:{}\" width=\"{width}\" height=\"{height}\" \
                     style=\"width:{width}px;max-width:100%;height:auto\" alt=\"\"></div>\n",
                    escape(&id)
                ));
            }
            Content::Original { html, .. } => {
                w.close();
                w.out.push_str(&format!(
                    "{ORIGINAL_START}<blockquote type=\"cite\" class=\"franko-original\" \
                     style=\"{QUOTE_STYLE}\">{html}</blockquote>{ORIGINAL_END}\n"
                ));
            }
        }
    }
    w.close();
    w.out
}

/// Höhe zur gewählten Breite bei festem Seitenverhältnis.
pub fn scaled_height(natural: (u32, u32), width: u32) -> u32 {
    let (nw, nh) = (u64::from(natural.0.max(1)), u64::from(natural.1));
    u32::try_from((u64::from(width) * nh + nw / 2) / nw)
        .unwrap_or(u32::MAX)
        .max(1)
}

fn class_of(role: Role) -> String {
    match role {
        Role::Own => String::new(),
        Role::Signature => format!(" class=\"{SIGNATURE_CLASS}\""),
        Role::Citation => format!(" class=\"{CITATION_CLASS}\""),
    }
}

#[derive(Default)]
struct Writer {
    out: String,
    /// Offene Listen (`ul`/`ol`), je Ebene.
    lists: Vec<&'static str>,
    quote: bool,
}

impl Writer {
    fn close_quote(&mut self) {
        if self.quote {
            self.out.push_str("</blockquote>\n");
            self.quote = false;
        }
    }

    /// Schließt Listen bis auf `keep` Ebenen.
    fn close_lists(&mut self, keep: usize) {
        while self.lists.len() > keep {
            if let Some(tag) = self.lists.pop() {
                self.out.push_str(&format!("</li></{tag}>"));
            }
            if self.lists.is_empty() {
                self.out.push('\n');
            }
        }
    }

    fn close(&mut self) {
        self.close_lists(0);
        self.close_quote();
    }

    fn list_item(&mut self, tag: &'static str, level: usize, class: &str, content: &str) {
        // Eine zweite Ebene ohne Punkt darüber wird erste Ebene.
        let level = level.min(self.lists.len());
        self.close_lists(level + 1);
        if self.lists.len() == level + 1 && self.lists[level] != tag {
            self.close_lists(level);
        }
        if self.lists.len() == level + 1 {
            self.out.push_str("</li>");
        } else {
            self.out
                .push_str(&format!("<{tag} style=\"{LIST_STYLE}\">"));
            self.lists.push(tag);
        }
        self.out.push_str(&format!("<li{class}>{content}"));
    }
}

/// Läufe als Inline-HTML; Leerzeichen, die HTML sonst zusammenfasst, als `&nbsp;`; Webadressen
/// ohne Link werden Links.
fn inline_html(runs: &[Run]) -> String {
    if runs.is_empty() {
        return "<br>".to_owned();
    }
    let text: String = runs.iter().map(|r| r.text.as_str()).collect();
    let bytes = text.as_bytes();
    let hard = |i: usize| -> bool {
        bytes[i] == b' ' && (i == 0 || i + 1 == bytes.len() || bytes[i - 1] == b' ')
    };
    let mut out = String::new();
    let mut base = 0;
    for r in runs {
        let mut pieces: Vec<(usize, usize, Option<String>)> = Vec::new();
        if let Some(url) = &r.style.link {
            pieces.push((0, r.text.len(), Some(url.clone())));
        } else {
            let mut at = 0;
            for link in find_links(&r.text) {
                pieces.push((at, link.start, None));
                let found = &r.text[link.clone()];
                let href = if found.to_ascii_lowercase().starts_with("www.") {
                    format!("https://{found}")
                } else {
                    found.to_owned()
                };
                pieces.push((link.start, link.end, Some(href)));
                at = link.end;
            }
            pieces.push((at, r.text.len(), None));
        }
        for (s, e, link) in pieces {
            if s == e {
                continue;
            }
            let mut t = String::new();
            for (i, c) in r.text[s..e].char_indices() {
                if c == ' ' && hard(base + s + i) {
                    t.push_str("&nbsp;");
                } else {
                    push_escaped(&mut t, c);
                }
            }
            if r.style.strike {
                t = format!("<s>{t}</s>");
            }
            if r.style.underline {
                t = format!("<u>{t}</u>");
            }
            if r.style.italic {
                t = format!("<i>{t}</i>");
            }
            if r.style.bold {
                t = format!("<b>{t}</b>");
            }
            if let Some(href) = link {
                t = format!("<a href=\"{}\">{t}</a>", escape(&href));
            }
            out.push_str(&t);
        }
        base += r.text.len();
    }
    out
}

fn push_escaped(out: &mut String, c: char) {
    match c {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        c => out.push(c),
    }
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        push_escaped(&mut out, c);
    }
    out
}

// ------------------------------------------------------------------------------------------------
// Einlesen

/// Textfassung eines Originals.
pub fn original_text(html: &str) -> String {
    mail_parser::html_to_text(html).trim().to_owned()
}

/// Original-Block aus (bereinigtem) HTML.
pub fn original_block(html: String) -> Block {
    let text = original_text(&html);
    Block::original(html, text)
}

/// HTML → Modell. Eigene Entwürfe kommen verlustfrei zurück; fremdes HTML (Einfügen) wird
/// bereinigt: Es bleiben Absätze, Überschriften, Listen, Zitate, fett, kursiv, unterstrichen,
/// durchgestrichen und Links. `images` löst `src` eines Bildes auf (`None`: Bild fällt weg).
pub fn from_html(html: &str, images: &mut dyn FnMut(&str) -> Option<ImageRef>) -> Document {
    let (html, originals) = take_originals(html);
    let cleaned = reader().clean(&html).to_string();
    let mut r = Reader {
        blocks: Vec::new(),
        line: Vec::new(),
        space: None,
        styles: vec![Style::default()],
        lists: Vec::new(),
        quote: 0,
        heading: 0,
        pre: 0,
        roles: vec![Role::Own],
        gap: false,
        originals,
        images,
    };
    for node in &parse_tree(&cleaned) {
        r.walk(node);
    }
    r.boundary();
    Document::new(r.blocks)
}

/// Schneidet Originale heraus und setzt Platzhalter ein.
fn take_originals(html: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(html.len());
    let mut originals = Vec::new();
    let mut rest = html;
    while let Some(s) = rest.find(ORIGINAL_START) {
        let after = &rest[s + ORIGINAL_START.len()..];
        let Some(e) = after.find(ORIGINAL_END) else {
            break;
        };
        let inner = after[..e].trim();
        let inner = inner
            .strip_prefix("<blockquote")
            .and_then(|r| r.split_once('>'))
            .map_or(inner, |(_, r)| r);
        let inner = inner.strip_suffix("</blockquote>").unwrap_or(inner);
        out.push_str(&rest[..s]);
        out.push_str(&format!(
            "<div data-franko-original=\"{}\"></div>",
            originals.len()
        ));
        originals.push(inner.to_owned());
        rest = &after[e + ORIGINAL_END.len()..];
    }
    out.push_str(rest);
    (out, originals)
}

/// Enge Positivliste fürs Einlesen.
fn reader() -> ammonia::Builder<'static> {
    let tags: HashSet<&str> = [
        "p",
        "div",
        "br",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "ul",
        "ol",
        "li",
        "blockquote",
        "pre",
        "b",
        "strong",
        "i",
        "em",
        "u",
        "ins",
        "s",
        "strike",
        "del",
        "a",
        "img",
        "span",
        "code",
        "table",
        "thead",
        "tbody",
        "tfoot",
        "tr",
        "td",
        "th",
        "hr",
    ]
    .into_iter()
    .collect();
    let drop: HashSet<&str> = [
        "script", "style", "title", "template", "xml", "object", "embed", "iframe", "noscript",
        "select", "textarea", "button",
    ]
    .into_iter()
    .collect();
    let mut attributes: HashMap<&str, HashSet<&str>> = HashMap::new();
    attributes.insert("a", ["href"].into_iter().collect());
    attributes.insert("img", ["src", "width"].into_iter().collect());
    attributes.insert("div", ["data-franko-original"].into_iter().collect());
    let mut b = ammonia::Builder::empty();
    b.tags(tags)
        .clean_content_tags(drop)
        .tag_attributes(attributes)
        .generic_attributes(["class", "style"].into_iter().collect())
        .filter_style_properties(
            [
                "font-weight",
                "font-style",
                "text-decoration",
                "text-decoration-line",
            ]
            .into_iter()
            .collect(),
        )
        .url_schemes(
            ["http", "https", "mailto", "cid", "data"]
                .into_iter()
                .collect(),
        )
        .url_relative(ammonia::UrlRelative::Deny)
        .link_rel(None)
        .strip_comments(true);
    b
}

struct Reader<'a> {
    blocks: Vec<Block>,
    line: Vec<Run>,
    /// Zusammengefasstes Leerzeichen, das noch aussteht (mit seinem Stil).
    space: Option<Style>,
    styles: Vec<Style>,
    lists: Vec<Kind>,
    quote: usize,
    heading: usize,
    pre: usize,
    roles: Vec<Role>,
    /// Hinter einem `</p>`: Ein folgendes `<p>` bekommt eine Leerzeile davor.
    gap: bool,
    originals: Vec<String>,
    images: &'a mut dyn FnMut(&str) -> Option<ImageRef>,
}

// Ein kleiner Baum aus der Ausgabe von ammonia. Die ist wohlgeformt (aus einem DOM serialisiert):
// Tags sind geschlossen, außer den leeren (`br`, `img`, `hr`); Text und Attribute kennen nur die
// Entitäten `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&nbsp;` (Zahlen werden trotzdem gelesen).

#[derive(Debug)]
enum Node {
    Element {
        name: String,
        attrs: Vec<(String, String)>,
        children: Vec<Node>,
    },
    Text(String),
}

const VOID: &[&str] = &[
    "br", "img", "hr", "wbr", "meta", "col", "area", "input", "source",
];

fn parse_tree(html: &str) -> Vec<Node> {
    // Stapel offener Elemente; ganz unten die Wurzel.
    let mut stack: Vec<Open> = vec![(String::new(), Vec::new(), Vec::new())];
    let mut rest = html;
    while !rest.is_empty() {
        let Some(lt) = rest.find('<') else {
            push_node(&mut stack, Node::Text(decode(rest)));
            break;
        };
        if lt > 0 {
            push_node(&mut stack, Node::Text(decode(&rest[..lt])));
        }
        rest = &rest[lt..];
        let Some(gt) = tag_end(rest) else {
            push_node(&mut stack, Node::Text(decode(rest)));
            break;
        };
        let tag = &rest[1..gt];
        rest = &rest[gt + 1..];
        if let Some(name) = tag.strip_prefix('/') {
            let name = name.trim().to_ascii_lowercase();
            if let Some(i) = stack.iter().rposition(|(n, ..)| *n == name)
                && i > 0
            {
                while stack.len() > i {
                    close_top(&mut stack);
                }
            }
            continue;
        }
        if tag.starts_with('!') || tag.starts_with('?') {
            continue;
        }
        let tag = tag.trim_end_matches('/');
        let name_end = tag.find(|c: char| c.is_whitespace()).unwrap_or(tag.len());
        let name = tag[..name_end].to_ascii_lowercase();
        let attrs = parse_attrs(&tag[name_end..]);
        if VOID.contains(&name.as_str()) {
            push_node(
                &mut stack,
                Node::Element {
                    name,
                    attrs,
                    children: Vec::new(),
                },
            );
        } else {
            stack.push((name, attrs, Vec::new()));
        }
    }
    while stack.len() > 1 {
        close_top(&mut stack);
    }
    stack.pop().map(|(.., c)| c).unwrap_or_default()
}

type Open = (String, Vec<(String, String)>, Vec<Node>);

fn push_node(stack: &mut [Open], node: Node) {
    if let Some((.., children)) = stack.last_mut() {
        children.push(node);
    }
}

fn close_top(stack: &mut Vec<Open>) {
    if let Some((name, attrs, children)) = stack.pop() {
        push_node(
            stack,
            Node::Element {
                name,
                attrs,
                children,
            },
        );
    }
}

/// Ende eines Tags (`>` außerhalb von Anführungszeichen).
fn tag_end(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in s.char_indices().skip(1) {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, '>') => return Some(i),
            _ => {}
        }
    }
    None
}

fn parse_attrs(mut s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    loop {
        s = s.trim_start();
        if s.is_empty() {
            return out;
        }
        let end = s
            .find(|c: char| c == '=' || c.is_whitespace())
            .unwrap_or(s.len());
        let name = s[..end].to_ascii_lowercase();
        s = s[end..].trim_start();
        let Some(after) = s.strip_prefix('=') else {
            out.push((name, String::new()));
            continue;
        };
        let after = after.trim_start();
        let (value, rest) = match after.chars().next() {
            Some(q @ ('"' | '\'')) => {
                let body = &after[1..];
                let close = body.find(q).unwrap_or(body.len());
                (&body[..close], body.get(close + 1..).unwrap_or(""))
            }
            _ => {
                let close = after.find(char::is_whitespace).unwrap_or(after.len());
                (&after[..close], &after[close..])
            }
        };
        out.push((name, decode(value)));
        s = rest;
    }
}

fn decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let semi = rest.find(';').filter(|&i| i <= 10);
        let entity = semi.map(|i| &rest[1..i]);
        let c = match entity {
            Some("amp") => Some('&'),
            Some("lt") => Some('<'),
            Some("gt") => Some('>'),
            Some("quot") => Some('"'),
            Some("apos") => Some('\''),
            Some("nbsp") => Some('\u{a0}'),
            Some(e) if e.starts_with("#x") || e.starts_with("#X") => {
                u32::from_str_radix(&e[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            Some(e) if e.starts_with('#') => e[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match (c, semi) {
            (Some(c), Some(i)) => {
                out.push(c);
                rest = &rest[i + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn attr(node: &Node, name: &str) -> Option<String> {
    let Node::Element { attrs, .. } = node else {
        return None;
    };
    attrs
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.clone())
}

fn safe_link(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    ["http://", "https://", "mailto:"]
        .iter()
        .any(|s| lower.starts_with(s))
}

/// Stil aus einem `style`-Attribut.
fn apply_css(style: &mut Style, css: &str) {
    for decl in css.split(';') {
        let Some((prop, value)) = decl.split_once(':') else {
            continue;
        };
        let value = value.trim().to_ascii_lowercase();
        match prop.trim().to_ascii_lowercase().as_str() {
            "font-weight" => {
                style.bold = match value.as_str() {
                    "bold" | "bolder" => true,
                    "normal" | "lighter" => false,
                    n => n.parse::<u32>().map_or(style.bold, |n| n >= 600),
                };
            }
            "font-style" => style.italic = value.starts_with("italic") || value == "oblique",
            "text-decoration" | "text-decoration-line" => {
                if value.contains("none") {
                    style.underline = false;
                    style.strike = false;
                }
                style.underline |= value.contains("underline");
                style.strike |= value.contains("line-through");
            }
            _ => {}
        }
    }
}

impl Reader<'_> {
    fn style(&self) -> Style {
        self.styles.last().cloned().unwrap_or_default()
    }

    fn role(&self) -> Role {
        self.roles.last().copied().unwrap_or_default()
    }

    fn kind(&self) -> (Kind, u8) {
        if let Some(k) = self.lists.last() {
            (*k, u8::from(self.lists.len() > 1))
        } else if self.quote > 0 {
            (Kind::Quote, 0)
        } else if self.heading > 0 {
            (Kind::Heading, 0)
        } else {
            (Kind::Paragraph, 0)
        }
    }

    fn push_block(&mut self, block: Block) {
        self.blocks.push(block.with_role(self.role()));
    }

    /// Beendet die Zeile; `force` auch, wenn sie leer ist (`<br>`).
    fn end_line(&mut self, force: bool) {
        self.space = None;
        if self.line.is_empty() && !force {
            return;
        }
        let (kind, level) = self.kind();
        let runs = std::mem::take(&mut self.line);
        self.push_block(Block::text(kind, runs).with_level(level));
    }

    fn boundary(&mut self) {
        self.end_line(false);
    }

    fn append(&mut self, c: char, style: &Style) {
        match self.line.last_mut() {
            Some(last) if last.style == *style => last.text.push(c),
            _ => self.line.push(Run::new(c.to_string(), style.clone())),
        }
    }

    fn flush_space(&mut self) {
        if let Some(style) = self.space.take() {
            self.append(' ', &style);
        }
    }

    fn text(&mut self, t: &str) {
        let style = self.style();
        if self.pre > 0 {
            for (i, piece) in t.split('\n').enumerate() {
                if i > 0 {
                    self.end_line(true);
                }
                for c in piece.chars() {
                    self.append(c, &style);
                }
            }
            return;
        }
        for c in t.chars() {
            if c == '\u{a0}' {
                self.flush_space();
                self.append(' ', &style);
            } else if c.is_whitespace() {
                if !self.line.is_empty() && self.space.is_none() {
                    self.space = Some(style.clone());
                }
            } else {
                self.flush_space();
                self.append(c, &style);
            }
        }
    }

    fn children(&mut self, node: &Node) {
        if let Node::Element { children, .. } = node {
            for child in children {
                self.walk(child);
            }
        }
    }

    fn walk(&mut self, node: &Node) {
        let name = match node {
            Node::Text(t) => {
                self.text(t);
                return;
            }
            Node::Element { name, .. } => name.clone(),
        };
        let role = attr(node, "class").and_then(|c| {
            c.split_whitespace().find_map(|c| match c {
                SIGNATURE_CLASS => Some(Role::Signature),
                CITATION_CLASS => Some(Role::Citation),
                _ => None,
            })
        });
        if let Some(role) = role {
            self.roles.push(role);
        }
        let mut style = self.style();
        let mut pushed_style = true;
        match name.as_str() {
            "b" | "strong" => style.bold = true,
            "i" | "em" => style.italic = true,
            "u" | "ins" => style.underline = true,
            "s" | "strike" | "del" => style.strike = true,
            "a" => {
                if let Some(href) = attr(node, "href").filter(|h| safe_link(h)) {
                    style.link = Some(href);
                }
            }
            _ => pushed_style = false,
        }
        if let Some(css) = attr(node, "style") {
            apply_css(&mut style, &css);
            pushed_style = true;
        }
        if pushed_style {
            self.styles.push(style);
        }
        self.element(&name, node);
        if pushed_style {
            self.styles.pop();
        }
        if role.is_some() {
            self.roles.pop();
        }
    }

    fn element(&mut self, name: &str, node: &Node) {
        match name {
            "br" => self.end_line(true),
            "p" => {
                self.boundary();
                if self.gap && !self.blocks.is_empty() {
                    let (kind, level) = self.kind();
                    self.push_block(Block::text(kind, Vec::new()).with_level(level));
                }
                self.children(node);
                self.boundary();
                self.gap = true;
            }
            "div" => {
                self.boundary();
                if let Some(n) = attr(node, "data-franko-original")
                    .and_then(|n| n.parse::<usize>().ok())
                    .and_then(|n| self.originals.get(n).cloned())
                {
                    self.blocks.push(original_block(n));
                    return;
                }
                self.gap = false;
                self.children(node);
                self.boundary();
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.block(node, |r, d| r.heading = r.heading.saturating_add_signed(d));
            }
            "ul" | "ol" => {
                let kind = if name == "ul" {
                    Kind::Bullet
                } else {
                    Kind::Number
                };
                self.boundary();
                self.gap = false;
                self.lists.push(kind);
                self.children(node);
                self.boundary();
                self.lists.pop();
            }
            "blockquote" => self.block(node, |r, d| r.quote = r.quote.saturating_add_signed(d)),
            "pre" => self.block(node, |r, d| r.pre = r.pre.saturating_add_signed(d)),
            "li" | "tr" | "table" | "thead" | "tbody" | "tfoot" | "hr" => {
                self.block(node, |_, _| {})
            }
            "td" | "th" => {
                if !self.line.is_empty() && self.space.is_none() {
                    self.space = Some(self.style());
                }
                self.children(node);
            }
            "img" => {
                let Some(src) = attr(node, "src") else {
                    return;
                };
                let Some(found) = (self.images)(&src) else {
                    return;
                };
                let width = attr(node, "width")
                    .and_then(|w| w.trim().trim_end_matches("px").parse::<u32>().ok())
                    .map_or_else(
                        || default_width(found.natural),
                        |w| clamp_width(w, found.natural),
                    );
                self.boundary();
                self.push_block(Block::image(found.image, found.natural, width));
            }
            _ => self.children(node),
        }
    }

    /// Blockelement: Zeile davor und danach beenden, Zustand für den Inhalt ändern.
    fn block(&mut self, node: &Node, change: fn(&mut Self, isize)) {
        self.boundary();
        self.gap = false;
        change(self, 1);
        self.children(node);
        self.boundary();
        change(self, -1);
    }
}

// ------------------------------------------------------------------------------------------------
// Markdown (Entwürfe aus 0.9)

/// Markdown-Entwurf → Modell. Wie in 0.9 ist jede Zeile eine Zeile (einfacher Umbruch bleibt
/// Umbruch); Überschriften, Listen, Zitate und Inline-Auszeichnung werden übernommen.
pub fn from_markdown(md: &str) -> Document {
    let mut blocks = Vec::new();
    let mut code = false;
    for line in md.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.trim_start().starts_with("```") {
            code = !code;
            continue;
        }
        if code {
            blocks.push(Block::paragraph(line));
            continue;
        }
        let body = line.trim_start();
        let level = u8::from(line.len() - body.len() >= 2);
        let (kind, rest) = if let Some(r) = strip_heading(body) {
            (Kind::Heading, r)
        } else if let Some(r) = body.strip_prefix('>') {
            (Kind::Quote, r.strip_prefix(' ').unwrap_or(r))
        } else if let Some(r) = ["- ", "* ", "+ "].iter().find_map(|p| body.strip_prefix(p)) {
            (Kind::Bullet, r)
        } else if let Some((n, r)) = body.split_once(". ")
            && (1..=3).contains(&n.len())
            && n.bytes().all(|c| c.is_ascii_digit())
        {
            (Kind::Number, r)
        } else {
            (Kind::Paragraph, body)
        };
        blocks.push(Block::text(kind, inline_markdown(rest)).with_level(level));
    }
    Document::new(blocks)
}

fn strip_heading(s: &str) -> Option<&str> {
    let hashes = s.len() - s.trim_start_matches('#').len();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    s[hashes..].strip_prefix(' ')
}

fn inline_markdown(s: &str) -> Vec<Run> {
    let mut styles = vec![Style::default()];
    let mut runs = Vec::new();
    let top = |styles: &Vec<Style>| styles.last().cloned().unwrap_or_default();
    for event in Parser::new_ext(s, Options::ENABLE_STRIKETHROUGH) {
        match event {
            Event::Start(Tag::Strong) => {
                let mut st = top(&styles);
                st.bold = true;
                styles.push(st);
            }
            Event::Start(Tag::Emphasis) => {
                let mut st = top(&styles);
                st.italic = true;
                styles.push(st);
            }
            Event::Start(Tag::Strikethrough) => {
                let mut st = top(&styles);
                st.strike = true;
                styles.push(st);
            }
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => {
                let mut st = top(&styles);
                if safe_link(&dest_url) {
                    st.link = Some(dest_url.to_string());
                }
                styles.push(st);
            }
            Event::End(
                TagEnd::Strong
                | TagEnd::Emphasis
                | TagEnd::Strikethrough
                | TagEnd::Link
                | TagEnd::Image,
            ) => {
                styles.pop();
            }
            Event::Text(t) | Event::Code(t) | Event::Html(t) | Event::InlineHtml(t) => {
                runs.push(Run::new(t.to_string(), top(&styles)));
            }
            Event::SoftBreak | Event::HardBreak => runs.push(Run::new(" ", top(&styles))),
            _ => {}
        }
    }
    runs
}

#[cfg(test)]
mod tests;
