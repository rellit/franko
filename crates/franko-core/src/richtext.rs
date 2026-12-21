//! Formatierter Text (M16, ADR 0021): das Dokumentmodell des WYSIWYG-Editors.
//!
//! Ein [`Document`] besteht aus Blöcken: Textblöcke (Absatz, Überschrift, Listenpunkt, Zitat)
//! mit Läufen gleichen Stils, Bilder und unveränderbare Originale (das HTML einer Mail, auf die
//! man antwortet). Der [`Editor`] hält Auswahl, vorgemerkten Stil und den Rückgängig-Stapel.
//!
//! Jede Änderung läuft über `splice`, das die ersetzten Blöcke für Rückgängig aufhebt; Tippen
//! wird wortweise zusammengefasst. Geänderte Blöcke bekommen eine neue Kennung (`id`), damit das
//! Widget nur sie neu auslegt.
//!
//! Positionen sind Byte-Versätze im Text eines Blocks; Bilder und Originale kennen nur 0
//! (davor) und 1 (dahinter).

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;

/// Höchste Listenebene (0 und 1: zwei Ebenen).
pub const MAX_LEVEL: u8 = 1;
/// Schmalste Bildbreite beim Ziehen am Griff.
pub const MIN_IMAGE_WIDTH: u32 = 24;
const UNDO_LIMIT: usize = 500;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn fresh_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

fn is_false(b: &bool) -> bool {
    !*b
}

// ------------------------------------------------------------------------------------------------
// Bausteine

/// Stil eines Laufs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    #[serde(skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub underline: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub strike: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

/// Auszeichnung, die die Leiste oder ein Kürzel umschaltet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mark {
    Bold,
    Italic,
    Underline,
    Strike,
}

impl Style {
    pub fn has(&self, mark: Mark) -> bool {
        match mark {
            Mark::Bold => self.bold,
            Mark::Italic => self.italic,
            Mark::Underline => self.underline,
            Mark::Strike => self.strike,
        }
    }

    pub fn set(&mut self, mark: Mark, on: bool) {
        match mark {
            Mark::Bold => self.bold = on,
            Mark::Italic => self.italic = on,
            Mark::Underline => self.underline = on,
            Mark::Strike => self.strike = on,
        }
    }

    pub fn is_plain(&self) -> bool {
        *self == Style::default()
    }
}

/// Art eines Textblocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    #[default]
    Paragraph,
    Heading,
    Bullet,
    Number,
    Quote,
}

impl Kind {
    pub fn is_list(self) -> bool {
        matches!(self, Kind::Bullet | Kind::Number)
    }
}

/// Wozu ein Block gehört: zum eigenen Text, zur Signatur oder zum Zitat der Mail, auf die man
/// antwortet (Kopfzeile „… schrieb:“, zitierte Zeilen, Original).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    #[default]
    Own,
    Signature,
    Citation,
}

fn is_own(r: &Role) -> bool {
    *r == Role::Own
}

/// Text gleichen Stils.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub text: String,
    #[serde(default, skip_serializing_if = "Style::is_plain")]
    pub style: Style,
}

impl Run {
    pub fn new(text: impl Into<String>, style: Style) -> Self {
        Self {
            text: text.into(),
            style,
        }
    }
}

/// Inhalt eines Blocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Content {
    Text {
        #[serde(default)]
        kind: Kind,
        /// Listenebene (0 oder 1), nur bei Listen.
        #[serde(default, skip_serializing_if = "is_zero")]
        level: u8,
        #[serde(default)]
        runs: Vec<Run>,
    },
    /// Bild: Kennung der Datei im Entwurf, natürliche Größe in Pixeln, gewählte Breite.
    Image {
        image: i64,
        natural: (u32, u32),
        width: u32,
    },
    /// Unveränderbares Original einer HTML-Mail (bereinigt) und seine Textfassung.
    Original { html: String, text: String },
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// Ein Block. Die Kennung wird nicht gesichert und beim Laden neu vergeben.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Block {
    #[serde(skip, default = "fresh_id")]
    pub id: u64,
    pub content: Content,
    #[serde(default, skip_serializing_if = "is_own")]
    pub role: Role,
}

impl PartialEq for Block {
    fn eq(&self, other: &Self) -> bool {
        self.content == other.content && self.role == other.role
    }
}

impl Eq for Block {}

impl Block {
    pub fn new(content: Content) -> Self {
        Self {
            id: fresh_id(),
            content,
            role: Role::Own,
        }
    }

    pub fn text(kind: Kind, runs: Vec<Run>) -> Self {
        Self::new(Content::Text {
            kind,
            level: 0,
            runs: normalize(runs),
        })
    }

    pub fn paragraph(text: &str) -> Self {
        Self::text(Kind::Paragraph, vec![Run::new(text, Style::default())])
    }

    pub fn image(image: i64, natural: (u32, u32), width: u32) -> Self {
        Self::new(Content::Image {
            image,
            natural,
            width: clamp_width(width, natural),
        })
    }

    pub fn original(html: String, text: String) -> Self {
        Self::new(Content::Original { html, text }).with_role(Role::Citation)
    }

    pub fn with_role(mut self, role: Role) -> Self {
        self.role = role;
        self
    }

    /// Gehört zur Signatur.
    pub fn signed(self) -> Self {
        self.with_role(Role::Signature)
    }

    /// Gehört zum Zitat.
    pub fn cited(self) -> Self {
        self.with_role(Role::Citation)
    }

    pub fn with_level(mut self, level: u8) -> Self {
        if let Content::Text { kind, level: l, .. } = &mut self.content
            && kind.is_list()
        {
            *l = level.min(MAX_LEVEL);
        }
        self
    }

    pub fn kind(&self) -> Option<Kind> {
        match &self.content {
            Content::Text { kind, .. } => Some(*kind),
            _ => None,
        }
    }

    pub fn level(&self) -> u8 {
        match &self.content {
            Content::Text { level, .. } => *level,
            _ => 0,
        }
    }

    pub fn runs(&self) -> Option<&[Run]> {
        match &self.content {
            Content::Text { runs, .. } => Some(runs),
            _ => None,
        }
    }

    /// Bild oder Original: nur als Ganzes auswählbar.
    pub fn is_atomic(&self) -> bool {
        !matches!(self.content, Content::Text { .. })
    }

    /// Text des Blocks (Bilder und Originale: leer).
    pub fn plain(&self) -> String {
        self.runs()
            .map(|r| r.iter().map(|r| r.text.as_str()).collect())
            .unwrap_or_default()
    }

    /// Länge in Bytes (Bilder und Originale: 1).
    pub fn len(&self) -> usize {
        self.runs()
            .map(|r| r.iter().map(|r| r.text.len()).sum())
            .unwrap_or(1)
    }

    /// Textblock ohne Text.
    pub fn is_empty(&self) -> bool {
        self.runs().is_some_and(<[Run]>::is_empty)
    }

    /// Gleicher Block mit neuem Inhalt und neuer Kennung.
    fn remake(&self, content: Content) -> Block {
        Block {
            id: fresh_id(),
            content,
            role: self.role,
        }
    }

    /// Gleicher Textblock (Art, Ebene, Rolle) mit anderen Läufen.
    fn with_runs(&self, runs: Vec<Run>) -> Block {
        let (kind, level) = match &self.content {
            Content::Text { kind, level, .. } => (*kind, *level),
            _ => (Kind::Paragraph, 0),
        };
        self.remake(Content::Text {
            kind,
            level,
            runs: normalize(runs),
        })
    }

    fn with_kind(&self, kind: Kind, level: u8) -> Block {
        let runs = self.runs().map(<[Run]>::to_vec).unwrap_or_default();
        let level = if kind.is_list() { level } else { 0 };
        self.remake(Content::Text { kind, level, runs })
    }

    fn renewed(mut self) -> Block {
        self.id = fresh_id();
        self
    }
}

/// Bildbreite innerhalb der Grenzen: mindestens [`MIN_IMAGE_WIDTH`], höchstens die natürliche
/// Breite.
pub fn clamp_width(width: u32, natural: (u32, u32)) -> u32 {
    let max = natural.0.max(1);
    width.clamp(MIN_IMAGE_WIDTH.min(max), max)
}

/// Größen im Bildmenü.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageSize {
    Small,
    Medium,
    Large,
    Original,
}

impl ImageSize {
    pub const ALL: [ImageSize; 4] = [
        ImageSize::Small,
        ImageSize::Medium,
        ImageSize::Large,
        ImageSize::Original,
    ];

    pub fn width(self, natural: (u32, u32)) -> u32 {
        let w = match self {
            ImageSize::Small => 240,
            ImageSize::Medium => 480,
            ImageSize::Large => 720,
            ImageSize::Original => natural.0,
        };
        clamp_width(w, natural)
    }
}

/// Breite eines neu eingefügten Bildes.
pub fn default_width(natural: (u32, u32)) -> u32 {
    ImageSize::Medium.width(natural)
}

/// Position: Block und Byte-Versatz im Text des Blocks (Bilder, Originale: 0 davor, 1 dahinter).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Pos {
    pub block: usize,
    pub offset: usize,
}

impl Pos {
    pub const fn new(block: usize, offset: usize) -> Self {
        Self { block, offset }
    }
}

// ------------------------------------------------------------------------------------------------
// Dokument

/// Ein formatierter Text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub blocks: Vec<Block>,
}

impl Default for Document {
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl Document {
    /// Dokument aus Blöcken; ohne Blöcke ein leerer Absatz.
    pub fn new(mut blocks: Vec<Block>) -> Self {
        if blocks.is_empty() {
            blocks.push(Block::paragraph(""));
        }
        Self { blocks }
    }

    /// Aus reinem Text: je Zeile ein Block; `> ` wird Zitat, `- ` Aufzählung, `1. ` Nummerierung
    /// (mit zwei Leerzeichen Einzug zweite Ebene).
    pub fn from_plain(text: &str) -> Self {
        Self::new(
            text.split('\n')
                .map(|l| parse_line(l.strip_suffix('\r').unwrap_or(l)))
                .collect(),
        )
    }

    pub fn text(&self, b: usize) -> String {
        self.blocks.get(b).map(Block::plain).unwrap_or_default()
    }

    pub fn len(&self, b: usize) -> usize {
        self.blocks.get(b).map_or(0, Block::len)
    }

    pub fn is_image(&self, b: usize) -> bool {
        matches!(
            self.blocks.get(b).map(|b| &b.content),
            Some(Content::Image { .. })
        )
    }

    pub fn is_original(&self, b: usize) -> bool {
        matches!(
            self.blocks.get(b).map(|b| &b.content),
            Some(Content::Original { .. })
        )
    }

    pub fn is_atomic(&self, b: usize) -> bool {
        self.blocks.get(b).is_some_and(Block::is_atomic)
    }

    pub fn image_width(&self, b: usize) -> Option<u32> {
        match self.blocks.get(b).map(|b| &b.content) {
            Some(Content::Image { width, .. }) => Some(*width),
            _ => None,
        }
    }

    /// Kennungen aller Bilder, in Reihenfolge.
    pub fn images(&self) -> Vec<i64> {
        self.blocks
            .iter()
            .filter_map(|b| match &b.content {
                Content::Image { image, .. } => Some(*image),
                _ => None,
            })
            .collect()
    }

    /// Kein Text und keine Bilder.
    pub fn is_empty(&self) -> bool {
        self.blocks.iter().all(|b| {
            b.runs()
                .is_some_and(|r| r.iter().all(|r| r.text.trim().is_empty()))
        })
    }

    pub fn start(&self) -> Pos {
        Pos::default()
    }

    pub fn end(&self) -> Pos {
        let b = self.blocks.len().saturating_sub(1);
        Pos::new(b, self.len(b))
    }

    /// Position im Dokument, auf eine Zeichengrenze gerundet.
    pub fn clamp(&self, p: Pos) -> Pos {
        let b = p.block.min(self.blocks.len().saturating_sub(1));
        let Some(block) = self.blocks.get(b) else {
            return Pos::default();
        };
        if block.is_atomic() {
            return Pos::new(b, p.offset.min(1));
        }
        let text = block.plain();
        Pos::new(b, text.floor_char_boundary(p.offset.min(text.len())))
    }

    /// Textfassung, die sich mit [`Document::from_plain`] wieder einlesen lässt.
    pub fn to_plain(&self) -> String {
        self.plain(false)
    }

    /// Textfassung für den Versand: Links als „Text <Adresse>“.
    pub fn to_text(&self) -> String {
        self.plain(true)
    }

    fn plain(&self, links: bool) -> String {
        let mut out: Vec<String> = Vec::new();
        let mut numbers = [0u32; MAX_LEVEL as usize + 1];
        for block in &self.blocks {
            match &block.content {
                Content::Text { kind, level, runs } => {
                    let text = runs_plain(runs, links);
                    let l = usize::from(*level).min(MAX_LEVEL as usize);
                    let indent = "  ".repeat(l);
                    match kind {
                        Kind::Number => {
                            numbers[l] += 1;
                            numbers[l + 1..].fill(0);
                        }
                        Kind::Bullet => {
                            numbers[l] = 0;
                            numbers[l + 1..].fill(0);
                        }
                        _ => numbers.fill(0),
                    }
                    out.push(match kind {
                        Kind::Bullet => format!("{indent}- {text}"),
                        Kind::Number => format!("{indent}{}. {text}", numbers[l]),
                        Kind::Quote => quote_line(&text),
                        Kind::Paragraph | Kind::Heading => text,
                    });
                }
                Content::Image { .. } => {
                    numbers.fill(0);
                    out.push(String::new());
                }
                Content::Original { text, .. } => {
                    numbers.fill(0);
                    out.extend(text.split('\n').map(quote_line));
                }
            }
        }
        out.join("\n")
    }

    /// Text der Signatur (Zeilen der Signaturblöcke), `None` ohne Signatur.
    pub fn signature_text(&self) -> Option<String> {
        let lines: Vec<String> = self
            .blocks
            .iter()
            .filter(|b| b.role == Role::Signature)
            .map(Block::plain)
            .collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    /// Bereich der Signaturblöcke.
    fn signature_range(&self) -> Option<Range<usize>> {
        let first = self.blocks.iter().position(|b| b.role == Role::Signature)?;
        let last = self
            .blocks
            .iter()
            .rposition(|b| b.role == Role::Signature)?;
        Some(first..last + 1)
    }

    /// Wo eine neue Signatur hinkommt: vor ein Zitat am Ende (Antwort über dem Zitat), sonst
    /// ans Ende.
    fn signature_slot(&self) -> usize {
        let trailing = self
            .blocks
            .iter()
            .rev()
            .take_while(|b| b.role == Role::Citation)
            .count();
        self.blocks.len() - trailing
    }

    /// Byte-Bereich der Auswahl `from..to` im Block `b`.
    fn span(&self, b: usize, from: Pos, to: Pos) -> (usize, usize) {
        let s = if b == from.block { from.offset } else { 0 };
        let e = if b == to.block {
            to.offset
        } else {
            self.len(b)
        };
        (s, e.max(s))
    }
}

fn quote_line(text: &str) -> String {
    if text.is_empty() {
        ">".to_owned()
    } else if text.starts_with('>') {
        format!(">{text}")
    } else {
        format!("> {text}")
    }
}

fn runs_plain(runs: &[Run], links: bool) -> String {
    let mut out = String::new();
    for r in runs {
        out.push_str(&r.text);
        if links
            && let Some(url) = &r.style.link
            && r.text.trim() != url.trim_start_matches("mailto:")
            && r.text.trim() != url
        {
            out.push_str(&format!(" <{url}>"));
        }
    }
    out
}

fn parse_line(line: &str) -> Block {
    let plain = |t: &str| vec![Run::new(t, Style::default())];
    if let Some(rest) = line.strip_prefix('>') {
        let rest = rest.strip_prefix(' ').unwrap_or(rest);
        return Block::text(Kind::Quote, plain(rest));
    }
    let body = line.trim_start_matches(' ');
    let indent = line.len() - body.len();
    let level = u8::from(indent >= 2);
    if indent <= 3 {
        if let Some(rest) = body.strip_prefix("- ") {
            return Block::text(Kind::Bullet, plain(rest)).with_level(level);
        }
        if let Some((n, rest)) = body.split_once(". ")
            && (1..=3).contains(&n.len())
            && n.bytes().all(|c| c.is_ascii_digit())
        {
            return Block::text(Kind::Number, plain(rest)).with_level(level);
        }
    }
    Block::text(Kind::Paragraph, plain(line))
}

// ------------------------------------------------------------------------------------------------
// Läufe

/// Leere Läufe weg, benachbarte gleichen Stils zusammen.
fn normalize(runs: Vec<Run>) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::with_capacity(runs.len());
    for r in runs {
        if r.text.is_empty() {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.style == r.style => last.text.push_str(&r.text),
            _ => out.push(r),
        }
    }
    out
}

/// Teilt die Läufe bei `offset` (Byte im Blocktext).
fn split_runs(runs: &[Run], offset: usize) -> (Vec<Run>, Vec<Run>) {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut pos = 0;
    for r in runs {
        let end = pos + r.text.len();
        if end <= offset {
            left.push(r.clone());
        } else if pos >= offset {
            right.push(r.clone());
        } else {
            let at = r.text.floor_char_boundary(offset - pos);
            left.push(Run::new(&r.text[..at], r.style.clone()));
            right.push(Run::new(&r.text[at..], r.style.clone()));
        }
        pos = end;
    }
    (left, right)
}

fn slice_runs(runs: &[Run], from: usize, to: usize) -> Vec<Run> {
    let (_, rest) = split_runs(runs, from);
    split_runs(&rest, to.saturating_sub(from)).0
}

fn remove_runs(runs: &[Run], from: usize, to: usize) -> Vec<Run> {
    let (mut left, rest) = split_runs(runs, from);
    left.extend(split_runs(&rest, to.saturating_sub(from)).1);
    normalize(left)
}

fn insert_runs(runs: &[Run], offset: usize, text: &str, style: &Style) -> Vec<Run> {
    let (mut left, right) = split_runs(runs, offset);
    left.push(Run::new(text, style.clone()));
    left.extend(right);
    normalize(left)
}

fn restyle_runs(runs: &[Run], from: usize, to: usize, f: &dyn Fn(&mut Style)) -> Vec<Run> {
    let (mut out, rest) = split_runs(runs, from);
    let (mid, tail) = split_runs(&rest, to.saturating_sub(from));
    out.extend(mid.into_iter().map(|mut r| {
        f(&mut r.style);
        r
    }));
    out.extend(tail);
    normalize(out)
}

fn concat(mut a: Vec<Run>, b: impl IntoIterator<Item = Run>) -> Vec<Run> {
    a.extend(b);
    normalize(a)
}

/// Stil des Zeichens links von `offset` (am Blockanfang: des ersten Zeichens).
fn style_at(runs: &[Run], offset: usize) -> Style {
    let mut pos = 0;
    for r in runs {
        let end = pos + r.text.len();
        if offset > pos && offset <= end {
            return r.style.clone();
        }
        pos = end;
    }
    runs.first().map(|r| r.style.clone()).unwrap_or_default()
}

/// Stil des Zeichens rechts von `offset`.
fn style_right(runs: &[Run], offset: usize) -> Option<Style> {
    let mut pos = 0;
    for r in runs {
        let end = pos + r.text.len();
        if offset >= pos && offset < end {
            return Some(r.style.clone());
        }
        pos = end;
    }
    None
}

// ------------------------------------------------------------------------------------------------
// Zeichen und Wörter

pub fn prev_grapheme(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())]
        .grapheme_indices(true)
        .next_back()
        .map_or(0, |(i, _)| i)
}

pub fn next_grapheme(text: &str, offset: usize) -> usize {
    let offset = offset.min(text.len());
    text[offset..]
        .graphemes(true)
        .next()
        .map_or(offset, |g| offset + g.len())
}

fn is_word(w: &str) -> bool {
    w.chars().any(char::is_alphanumeric)
}

/// Wortanfang links von `offset` (Strg+Links).
pub fn prev_word(text: &str, offset: usize) -> usize {
    let mut last = 0;
    for (i, w) in text.split_word_bound_indices() {
        if i >= offset {
            break;
        }
        if is_word(w) {
            last = i;
        }
    }
    last
}

/// Wortende rechts von `offset` (Strg+Rechts).
pub fn next_word(text: &str, offset: usize) -> usize {
    text.split_word_bound_indices()
        .map(|(i, w)| (i + w.len(), w))
        .find(|(end, w)| *end > offset && is_word(w))
        .map_or(text.len(), |(end, _)| end)
}

/// Wort um `offset` (Doppelklick); zwischen Wörtern das Stück dazwischen.
pub fn word_bounds(text: &str, offset: usize) -> (usize, usize) {
    let mut found = None;
    for (i, w) in text.split_word_bound_indices() {
        let end = i + w.len();
        if offset >= i && offset < end {
            return (i, end);
        }
        if offset == end {
            found = Some((i, end));
        }
    }
    found.unwrap_or((offset, offset))
}

/// Zeichen für Markdown-Kürzel am Ende von `t`: Anfang der öffnenden Markierung und ihre
/// Länge (2 = fett, 1 = kursiv).
fn inline_marker(t: &str) -> Option<(usize, usize)> {
    let body_ok = |b: &str| {
        !b.is_empty()
            && !b.starts_with(char::is_whitespace)
            && !b.ends_with(char::is_whitespace)
            && !b.starts_with('*')
            && !b.ends_with('*')
    };
    let before_ok = |i: usize| t[..i].chars().next_back().is_none_or(char::is_whitespace);
    if let Some(body) = t.strip_suffix("**") {
        let end = body.len();
        let open = t[..end].rfind("**")?;
        return (body_ok(&t[open + 2..end]) && before_ok(open)).then_some((open, 2));
    }
    let end = t.strip_suffix('*')?.len();
    let open = t[..end].rfind('*')?;
    (body_ok(&t[open + 1..end]) && before_ok(open)).then_some((open, 1))
}

// ------------------------------------------------------------------------------------------------
// Editor

/// Ersetzung von Blöcken, wie sie Rückgängig braucht: Ab `at` stehen `new_len` neue Blöcke, wo
/// vorher `old` stand.
#[derive(Debug, Clone)]
struct Splice {
    at: usize,
    old: Vec<Block>,
    new_len: usize,
}

/// Fügt eine Ersetzung an; liegt sie ganz in der vorigen, verschmelzen beide (Tippen im selben
/// Block merkt sich nur den Ausgangszustand).
fn push_splice(list: &mut Vec<Splice>, s: Splice) {
    if let Some(p) = list.last_mut()
        && s.at >= p.at
        && s.at + s.old.len() <= p.at + p.new_len
    {
        p.new_len = p.new_len + s.new_len - s.old.len();
        return;
    }
    list.push(s);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StepKind {
    Typing,
    Erase,
    Resize(usize),
    Other,
}

#[derive(Debug, Clone)]
struct Step {
    splices: Vec<Splice>,
    /// Auswahl (Anker, Cursor) davor und danach.
    before: (Pos, Pos),
    after: (Pos, Pos),
    kind: StepKind,
}

/// Dokument mit Auswahl und Rückgängig.
#[derive(Debug, Clone)]
pub struct Editor {
    doc: Document,
    anchor: Pos,
    head: Pos,
    /// Stil für die nächste Eingabe (Strg+B ohne Auswahl, nach einem Kürzel).
    typing: Option<Style>,
    /// IME-Komposition, noch nicht übernommen.
    preedit: Option<String>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    pending: Vec<Splice>,
    /// Der letzte Schritt nimmt weitere gleichartige Änderungen auf.
    open: bool,
}

impl Default for Editor {
    fn default() -> Self {
        Self::new(Document::default())
    }
}

impl Editor {
    pub fn new(doc: Document) -> Self {
        let doc = Document::new(doc.blocks);
        Self {
            doc,
            anchor: Pos::default(),
            head: Pos::default(),
            typing: None,
            preedit: None,
            undo: Vec::new(),
            redo: Vec::new(),
            pending: Vec::new(),
            open: false,
        }
    }

    pub fn doc(&self) -> &Document {
        &self.doc
    }

    /// Ersetzt das Dokument (z. B. Moduswechsel); Rückgängig beginnt neu.
    pub fn set_document(&mut self, doc: Document) {
        *self = Self::new(doc);
    }

    pub fn anchor(&self) -> Pos {
        self.anchor
    }

    pub fn head(&self) -> Pos {
        self.head
    }

    /// Auswahl von vorn nach hinten.
    pub fn selection(&self) -> (Pos, Pos) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    pub fn has_selection(&self) -> bool {
        self.anchor != self.head
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn preedit(&self) -> Option<&str> {
        self.preedit.as_deref()
    }

    pub fn set_preedit(&mut self, text: Option<String>) {
        if self.preedit.is_none() && text.as_deref().is_some_and(|t| !t.is_empty()) {
            // Die Komposition ersetzt die Auswahl.
            let before = self.sel();
            let p = self.delete_selection();
            self.set_cursor(p);
            self.commit(before, StepKind::Other, false);
        }
        self.preedit = text.filter(|t| !t.is_empty());
    }

    // --------------------------------------------------------------------------------------------
    // Bewegen und Auswählen

    pub fn move_to(&mut self, pos: Pos, extend: bool) {
        let pos = self.doc.clamp(pos);
        self.head = pos;
        if !extend {
            self.anchor = pos;
        }
        self.typing = None;
        self.open = false;
    }

    pub fn select(&mut self, anchor: Pos, head: Pos) {
        self.move_to(anchor, false);
        self.move_to(head, true);
    }

    pub fn select_all(&mut self) {
        self.select(self.doc.start(), self.doc.end());
    }

    /// Wort um `pos` (Doppelklick).
    pub fn select_word(&mut self, pos: Pos) {
        let pos = self.doc.clamp(pos);
        if self.doc.is_atomic(pos.block) {
            self.select(Pos::new(pos.block, 0), Pos::new(pos.block, 1));
            return;
        }
        let (s, e) = word_bounds(&self.doc.text(pos.block), pos.offset);
        self.select(Pos::new(pos.block, s), Pos::new(pos.block, e));
    }

    /// Ganzer Block (Dreifachklick).
    pub fn select_block(&mut self, pos: Pos) {
        let b = self.doc.clamp(pos).block;
        self.select(Pos::new(b, 0), Pos::new(b, self.doc.len(b)));
    }

    /// Ein Zeichen (Graphem) nach links, über Blockgrenzen.
    pub fn left(&self, p: Pos) -> Pos {
        if p.offset > 0 {
            if self.doc.is_atomic(p.block) {
                return Pos::new(p.block, 0);
            }
            return Pos::new(p.block, prev_grapheme(&self.doc.text(p.block), p.offset));
        }
        if p.block == 0 {
            return p;
        }
        Pos::new(p.block - 1, self.doc.len(p.block - 1))
    }

    pub fn right(&self, p: Pos) -> Pos {
        let len = self.doc.len(p.block);
        if p.offset < len {
            if self.doc.is_atomic(p.block) {
                return Pos::new(p.block, 1);
            }
            return Pos::new(p.block, next_grapheme(&self.doc.text(p.block), p.offset));
        }
        if p.block + 1 >= self.doc.blocks.len() {
            return p;
        }
        Pos::new(p.block + 1, 0)
    }

    pub fn word_left(&self, p: Pos) -> Pos {
        if p.offset == 0 || self.doc.is_atomic(p.block) {
            return self.left(p);
        }
        Pos::new(p.block, prev_word(&self.doc.text(p.block), p.offset))
    }

    pub fn word_right(&self, p: Pos) -> Pos {
        if p.offset >= self.doc.len(p.block) || self.doc.is_atomic(p.block) {
            return self.right(p);
        }
        Pos::new(p.block, next_word(&self.doc.text(p.block), p.offset))
    }

    fn char_before(&self, p: Pos) -> Option<char> {
        let text = self.doc.text(p.block);
        text[..p.offset.min(text.len())].chars().next_back()
    }

    // --------------------------------------------------------------------------------------------
    // Stil

    /// Stil für das nächste getippte Zeichen: vorgemerkt oder der links vom Cursor; am Ende
    /// eines Links ohne Link.
    fn typing_style(&self) -> Style {
        if let Some(s) = &self.typing {
            return s.clone();
        }
        let (from, _) = self.selection();
        let Some(runs) = self.doc.blocks[from.block].runs() else {
            return Style::default();
        };
        let mut style = style_at(runs, from.offset);
        if style.link.is_some() && style_right(runs, from.offset).and_then(|s| s.link) != style.link
        {
            style.link = None;
        }
        style
    }

    /// Stil, den die Leiste zeigt: bei Auswahl, was für alles Gewählte gilt; sonst der Stil der
    /// nächsten Eingabe.
    pub fn marks(&self) -> Style {
        if !self.has_selection() {
            if let Some(s) = &self.typing {
                return s.clone();
            }
            return self.doc.blocks[self.head.block]
                .runs()
                .map(|r| style_at(r, self.head.offset))
                .unwrap_or_default();
        }
        let (from, to) = self.selection();
        let mut all: Option<Style> = None;
        for b in from.block..=to.block {
            let Some(runs) = self.doc.blocks[b].runs() else {
                continue;
            };
            let (s, e) = self.doc.span(b, from, to);
            for r in slice_runs(runs, s, e) {
                all = Some(match all {
                    None => r.style,
                    Some(a) => Style {
                        bold: a.bold && r.style.bold,
                        italic: a.italic && r.style.italic,
                        underline: a.underline && r.style.underline,
                        strike: a.strike && r.style.strike,
                        link: if a.link == r.style.link { a.link } else { None },
                    },
                });
            }
        }
        all.unwrap_or_else(|| self.typing_style())
    }

    /// Strg+B usw.: bei Auswahl für alles Gewählte (sind schon alle so, wieder aus), sonst für
    /// die nächste Eingabe.
    pub fn toggle(&mut self, mark: Mark) {
        let mut style = self.marks();
        let on = !style.has(mark);
        if !self.has_selection() {
            style.set(mark, on);
            self.typing = Some(style);
            return;
        }
        let before = self.sel();
        let (from, to) = self.selection();
        self.restyle(from, to, &|s| s.set(mark, on));
        self.commit(before, StepKind::Other, false);
    }

    fn restyle(&mut self, from: Pos, to: Pos, f: &dyn Fn(&mut Style)) {
        for b in from.block..=to.block {
            let block = &self.doc.blocks[b];
            let Some(runs) = block.runs() else {
                continue;
            };
            let (s, e) = self.doc.span(b, from, to);
            if s == e {
                continue;
            }
            let new = restyle_runs(runs, s, e, f);
            if new != runs {
                let block = block.with_runs(new);
                self.splice(b..b + 1, vec![block]);
            }
        }
    }

    /// Link der Auswahl bzw. des Links unter dem Cursor setzen oder entfernen.
    pub fn set_link(&mut self, url: Option<String>) {
        let (from, to) = if self.has_selection() {
            self.selection()
        } else if let Some(r) = self.link_range(self.head) {
            r
        } else {
            return;
        };
        let before = self.sel();
        self.restyle(from, to, &|s| s.link = url.clone());
        self.commit(before, StepKind::Other, false);
    }

    /// Text als Link an der Cursorposition (ersetzt die Auswahl).
    pub fn insert_link(&mut self, text: &str, url: &str) {
        let text = if text.trim().is_empty() { url } else { text };
        let before = self.sel();
        let mut style = self.typing_style();
        style.link = Some(url.to_owned());
        let at = self.delete_selection();
        let end = self.insert_inline(at, text, &style);
        self.set_cursor(end);
        self.commit(before, StepKind::Other, false);
    }

    /// Link an `pos`: unter dem Zeichen rechts, sonst links davon.
    pub fn link_at(&self, pos: Pos) -> Option<String> {
        let runs = self.doc.blocks.get(pos.block)?.runs()?;
        style_right(runs, pos.offset)
            .and_then(|s| s.link)
            .or_else(|| style_at(runs, pos.offset).link.filter(|_| pos.offset > 0))
    }

    /// Ausdehnung des Links an `pos`.
    pub fn link_range(&self, pos: Pos) -> Option<(Pos, Pos)> {
        let url = self.link_at(pos)?;
        let runs = self.doc.blocks[pos.block].runs()?;
        let mut start = None;
        let mut at = 0;
        for r in runs {
            let end = at + r.text.len();
            if r.style.link.as_deref() == Some(url.as_str()) {
                let s = *start.get_or_insert(at);
                if pos.offset >= s && pos.offset <= end {
                    return Some((Pos::new(pos.block, s), Pos::new(pos.block, end)));
                }
            } else {
                start = None;
            }
            at = end;
        }
        None
    }

    // --------------------------------------------------------------------------------------------
    // Blockarten

    /// Blöcke der Auswahl; endet sie am Anfang eines Blocks, zählt der nicht mit.
    fn selected_blocks(&self) -> Range<usize> {
        let (from, to) = self.selection();
        let last = if to.block > from.block && to.offset == 0 {
            to.block - 1
        } else {
            to.block
        };
        from.block..last + 1
    }

    /// Art der gewählten Textblöcke, wenn alle gleich sind.
    pub fn kind_at(&self) -> Option<Kind> {
        let mut kinds = self
            .selected_blocks()
            .filter_map(|b| self.doc.blocks[b].kind());
        let first = kinds.next()?;
        kinds.all(|k| k == first).then_some(first)
    }

    /// Überschrift, Liste, Zitat für die gewählten Blöcke; sind schon alle so, wieder Absatz.
    pub fn toggle_kind(&mut self, kind: Kind) {
        let target = if self.kind_at() == Some(kind) {
            Kind::Paragraph
        } else {
            kind
        };
        let before = self.sel();
        for b in self.selected_blocks() {
            let block = &self.doc.blocks[b];
            let Some(old) = block.kind() else {
                continue;
            };
            if old == target {
                continue;
            }
            let level = if old.is_list() { block.level() } else { 0 };
            let new = block.with_kind(target, level);
            self.splice(b..b + 1, vec![new]);
        }
        self.commit(before, StepKind::Other, false);
    }

    /// Tab und Umschalt+Tab in Listen. `false`, wenn nichts einzurücken war (dann wandert der
    /// Fokus weiter).
    pub fn indent(&mut self, more: bool) -> bool {
        let before = self.sel();
        let mut changed = false;
        for b in self.selected_blocks() {
            let block = &self.doc.blocks[b];
            let (Some(kind), level) = (block.kind(), block.level()) else {
                continue;
            };
            if !kind.is_list() {
                continue;
            }
            let new_level = if more {
                let prev_list = b > 0 && self.doc.blocks[b - 1].kind().is_some_and(Kind::is_list);
                if level >= MAX_LEVEL || !prev_list {
                    continue;
                }
                level + 1
            } else {
                if level == 0 {
                    continue;
                }
                level - 1
            };
            let new = block.with_kind(kind, new_level);
            self.splice(b..b + 1, vec![new]);
            changed = true;
        }
        self.commit(before, StepKind::Other, false);
        changed
    }

    // --------------------------------------------------------------------------------------------
    // Eingabe

    /// Getippter Text (eine Taste oder eine IME-Übernahme). Tippen wird wortweise
    /// zusammengefasst; Markdown-Kürzel (`- `, `1. `, `> `, `# `, `**fett**`, `*kursiv*`) wirken
    /// als eigener Schritt.
    pub fn type_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if text.contains(['\n', '\r']) {
            self.insert(text);
            return;
        }
        self.preedit = None;
        let before = self.sel();
        let style = self.typing_style();
        let had_selection = self.has_selection();
        let at = self.delete_selection();
        let word_start = !text.starts_with(char::is_whitespace)
            && self.char_before(at).is_some_and(char::is_whitespace);
        let end = self.insert_inline(at, text, &style);
        self.set_cursor(end);
        let merge = self.open && !had_selection && !word_start;
        self.commit(before, StepKind::Typing, merge);
        match text {
            " " => self.block_shortcut(),
            "*" => self.inline_shortcut(),
            _ => {}
        }
    }

    /// Eingefügter Text: Zeilen werden Blöcke (in der Art des Blocks am Cursor), ein Schritt.
    pub fn insert(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let style = {
            let mut s = self.typing_style();
            s.link = None;
            s
        };
        let (from, _) = self.selection();
        let (kind, level) = match self.doc.blocks[from.block].kind() {
            Some(k) if k != Kind::Heading => (k, self.doc.blocks[from.block].level()),
            _ => (Kind::Paragraph, 0),
        };
        let blocks = text
            .split('\n')
            .map(|l| Block::text(kind, vec![Run::new(l, style.clone())]).with_level(level))
            .collect();
        self.insert_document(Document { blocks });
    }

    /// Fügt ein Dokument ein (Einfügen aus der Zwischenablage): Der erste Block verschmilzt mit
    /// dem Text vor dem Cursor, der letzte mit dem dahinter.
    pub fn insert_document(&mut self, doc: Document) {
        self.preedit = None;
        let before = self.sel();
        let at = self.delete_selection();
        let blocks = doc
            .blocks
            .into_iter()
            .map(|b| {
                let atomic = b.is_atomic();
                let b = b.renewed();
                if atomic { b } else { b.with_role(Role::Own) }
            })
            .collect();
        let end = self.insert_blocks(at, blocks);
        self.set_cursor(end);
        self.commit(before, StepKind::Other, false);
    }

    pub fn enter(&mut self) {
        self.preedit = None;
        let before = self.sel();
        let h = self.delete_selection();
        let b = h.block;
        let block = self.doc.blocks[b].clone();
        let end = match &block.content {
            Content::Text { kind, level, runs } => {
                let (kind, level) = (*kind, *level);
                if runs.is_empty() && (kind.is_list() || kind == Kind::Quote) {
                    // Leerer Listenpunkt oder leere Zitatzeile: eine Ebene zurück bzw. Absatz.
                    let mut new = if level > 0 {
                        block.with_kind(kind, level - 1)
                    } else {
                        block.with_kind(Kind::Paragraph, 0)
                    };
                    if new.role == Role::Citation {
                        new.role = Role::Own;
                    }
                    self.splice(b..b + 1, vec![new]);
                    h
                } else {
                    let (l, r) = split_runs(runs, h.offset);
                    let next = if kind == Kind::Heading && r.is_empty() {
                        Kind::Paragraph
                    } else {
                        kind
                    };
                    let mut right = Block::text(next, r).with_level(level);
                    right.role = match block.role {
                        Role::Citation if right.is_empty() => Role::Own,
                        role => role,
                    };
                    let left = block.with_runs(l);
                    self.splice(b..b + 1, vec![left, right]);
                    Pos::new(b + 1, 0)
                }
            }
            _ => {
                let at = if h.offset == 0 { b } else { b + 1 };
                self.splice(at..at, vec![Block::paragraph("")]);
                Pos::new(b + 1, 0)
            }
        };
        self.set_cursor(end);
        self.commit(before, StepKind::Other, false);
    }

    pub fn backspace(&mut self) {
        self.preedit = None;
        let before = self.sel();
        if self.has_selection() {
            let p = self.delete_selection();
            self.set_cursor(p);
            self.commit(before, StepKind::Other, false);
            return;
        }
        let h = self.head;
        let b = h.block;
        let block = self.doc.blocks[b].clone();
        let end = match &block.content {
            Content::Text { .. } if h.offset > 0 => {
                let p = prev_grapheme(&block.plain(), h.offset);
                self.delete_range(Pos::new(b, p), h)
            }
            Content::Text { kind, level, .. } => {
                if *kind != Kind::Paragraph || *level > 0 {
                    // Am Blockanfang erst Ebene, dann Art aufheben.
                    let new = if *level > 0 {
                        block.with_kind(*kind, level - 1)
                    } else {
                        block.with_kind(Kind::Paragraph, 0)
                    };
                    self.splice(b..b + 1, vec![new]);
                    h
                } else if b == 0 {
                    h
                } else if self.doc.blocks[b - 1].is_atomic() {
                    self.splice(b - 1..b, Vec::new());
                    Pos::new(b - 1, 0)
                } else {
                    self.join(b - 1)
                }
            }
            _ if h.offset > 0 => self.remove_block(b),
            _ if b > 0 => {
                let prev = &self.doc.blocks[b - 1];
                let (gone, len) = (prev.is_atomic() || prev.is_empty(), prev.len());
                if gone {
                    self.splice(b - 1..b, Vec::new());
                    Pos::new(b - 1, 0)
                } else {
                    Pos::new(b - 1, len)
                }
            }
            _ => h,
        };
        self.set_cursor(end);
        let merge = self.open;
        self.commit(before, StepKind::Erase, merge);
    }

    pub fn delete(&mut self) {
        self.preedit = None;
        let before = self.sel();
        if self.has_selection() {
            let p = self.delete_selection();
            self.set_cursor(p);
            self.commit(before, StepKind::Other, false);
            return;
        }
        let h = self.head;
        let b = h.block;
        let block = self.doc.blocks[b].clone();
        let has_next = b + 1 < self.doc.blocks.len();
        let end = match &block.content {
            Content::Text { .. } if h.offset < block.len() => {
                let n = next_grapheme(&block.plain(), h.offset);
                self.delete_range(h, Pos::new(b, n))
            }
            Content::Text { .. } if has_next => {
                if self.doc.blocks[b + 1].is_atomic() {
                    self.splice(b + 1..b + 2, Vec::new());
                    h
                } else {
                    self.join(b)
                }
            }
            Content::Text { .. } => h,
            _ if h.offset == 0 => self.remove_block(b),
            _ if has_next => {
                let next = &self.doc.blocks[b + 1];
                if next.is_atomic() || next.is_empty() {
                    self.splice(b + 1..b + 2, Vec::new());
                }
                h
            }
            _ => h,
        };
        self.set_cursor(end);
        let merge = self.open;
        self.commit(before, StepKind::Erase, merge);
    }

    /// Ersetzt den Bereich `from..to` durch `text` (Rechtschreibvorschlag), ein Schritt.
    pub fn replace(&mut self, from: Pos, to: Pos, text: &str) {
        self.select(from, to);
        let before = self.sel();
        let style = self.marks();
        let at = self.delete_selection();
        let end = self.insert_inline(at, text, &style);
        self.set_cursor(end);
        self.commit(before, StepKind::Other, false);
    }

    // --------------------------------------------------------------------------------------------
    // Bilder

    /// Bild an der Cursorposition; der Block wird dort geteilt, das Bild ist danach gewählt.
    pub fn insert_image(&mut self, image: i64, natural: (u32, u32), width: u32) {
        self.preedit = None;
        let before = self.sel();
        let h = self.delete_selection();
        let b = h.block;
        let img = Block::image(image, natural, width);
        let block = self.doc.blocks[b].clone();
        let at = match block.runs() {
            None => {
                let at = if h.offset == 0 { b } else { b + 1 };
                self.splice(at..at, vec![img]);
                at
            }
            Some(runs) => {
                let (l, r) = split_runs(runs, h.offset);
                let mut out = Vec::new();
                if !l.is_empty() {
                    out.push(block.with_runs(l));
                }
                let at = b + out.len();
                out.push(img);
                out.push(block.with_runs(r));
                self.splice(b..b + 1, out);
                at
            }
        };
        self.anchor = Pos::new(at, 0);
        self.head = Pos::new(at, 1);
        self.commit(before, StepKind::Other, false);
    }

    /// Neue Breite für das Bild im Block `b`. `start` beginnt einen Schritt (Griff gepackt,
    /// Menü); folgende Aufrufe ohne `start` gehören zum selben Schritt.
    pub fn resize_image(&mut self, b: usize, width: u32, start: bool) {
        let Some(block) = self.doc.blocks.get(b) else {
            return;
        };
        let Content::Image {
            image,
            natural,
            width: old,
        } = &block.content
        else {
            return;
        };
        let w = clamp_width(width, *natural);
        if w == *old {
            if start {
                self.open = false;
            }
            return;
        }
        let new = block.remake(Content::Image {
            image: *image,
            natural: *natural,
            width: w,
        });
        let before = self.sel();
        self.splice(b..b + 1, vec![new]);
        let merge = self.open && !start;
        self.commit(before, StepKind::Resize(b), merge);
    }

    // --------------------------------------------------------------------------------------------
    // Signatur

    /// Tauscht die Signaturblöcke aus (leer: entfernen). Ohne Signatur kommt sie vor ein Zitat
    /// am Ende, sonst ans Ende, mit einer Leerzeile Abstand.
    pub fn replace_signature(&mut self, blocks: Vec<Block>) {
        let mut blocks: Vec<Block> = blocks
            .into_iter()
            .map(|b| b.renewed().with_role(Role::Signature))
            .collect();
        let before = self.sel();
        let range = match self.doc.signature_range() {
            Some(r) => r,
            None if blocks.is_empty() => return,
            None => {
                let at = self.doc.signature_slot();
                if at > 0 && !self.doc.blocks[at - 1].is_empty() {
                    blocks.insert(0, Block::paragraph(""));
                }
                if at < self.doc.blocks.len() {
                    blocks.push(Block::paragraph(""));
                }
                at..at
            }
        };
        self.splice(range, blocks);
        if self.doc.blocks.is_empty() {
            self.splice(0..0, vec![Block::paragraph("")]);
        }
        self.anchor = self.doc.clamp(self.anchor);
        self.head = self.doc.clamp(self.head);
        self.commit(before, StepKind::Other, false);
    }

    // --------------------------------------------------------------------------------------------
    // Zwischenablage

    /// Auswahl als Text (Zeilen ohne Listenzeichen).
    pub fn selected_text(&self) -> String {
        let (from, to) = self.selection();
        let mut out = Vec::new();
        for b in from.block..=to.block {
            match &self.doc.blocks[b].content {
                Content::Text { .. } => {
                    let (s, e) = self.doc.span(b, from, to);
                    out.push(self.doc.text(b)[s..e].to_owned());
                }
                Content::Original { text, .. } => out.push(text.clone()),
                Content::Image { .. } => {}
            }
        }
        out.join("\n")
    }

    /// Auswahl als Dokument (Kopieren mit Formatierung).
    pub fn selected_document(&self) -> Document {
        let (from, to) = self.selection();
        let mut blocks = Vec::new();
        for b in from.block..=to.block {
            let block = &self.doc.blocks[b];
            match block.runs() {
                Some(runs) => {
                    let (s, e) = self.doc.span(b, from, to);
                    blocks.push(block.with_runs(slice_runs(runs, s, e)));
                }
                None => {
                    let s = if b == from.block { from.offset } else { 0 };
                    let e = if b == to.block { to.offset } else { 1 };
                    if s < e {
                        blocks.push(block.clone().renewed());
                    }
                }
            }
        }
        Document::new(blocks)
    }

    // --------------------------------------------------------------------------------------------
    // Rückgängig

    pub fn undo(&mut self) -> bool {
        let Some(step) = self.undo.pop() else {
            return false;
        };
        let inverse = self.revert(step);
        self.redo.push(inverse);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(step) = self.redo.pop() else {
            return false;
        };
        let inverse = self.revert(step);
        self.undo.push(inverse);
        true
    }

    /// Macht einen Schritt rückgängig und gibt den Schritt zurück, der das wieder aufhebt.
    fn revert(&mut self, step: Step) -> Step {
        let mut inverse = Vec::with_capacity(step.splices.len());
        for s in step.splices.into_iter().rev() {
            let old_len = s.old.len();
            let removed: Vec<Block> = self
                .doc
                .blocks
                .splice(s.at..s.at + s.new_len, s.old)
                .collect();
            inverse.push(Splice {
                at: s.at,
                old: removed,
                new_len: old_len,
            });
        }
        self.anchor = self.doc.clamp(step.before.0);
        self.head = self.doc.clamp(step.before.1);
        self.typing = None;
        self.preedit = None;
        self.open = false;
        Step {
            splices: inverse,
            before: step.after,
            after: step.before,
            kind: step.kind,
        }
    }

    // --------------------------------------------------------------------------------------------
    // Innenleben

    fn sel(&self) -> (Pos, Pos) {
        (self.anchor, self.head)
    }

    fn set_cursor(&mut self, p: Pos) {
        let p = self.doc.clamp(p);
        self.anchor = p;
        self.head = p;
    }

    fn splice(&mut self, range: Range<usize>, new: Vec<Block>) {
        let at = range.start;
        let new_len = new.len();
        let old: Vec<Block> = self.doc.blocks.splice(range, new).collect();
        push_splice(&mut self.pending, Splice { at, old, new_len });
    }

    /// Schließt eine Änderung ab: neuer Schritt oder (`merge`) Teil des letzten.
    fn commit(&mut self, before: (Pos, Pos), kind: StepKind, merge: bool) {
        if self.pending.is_empty() {
            return;
        }
        let splices = std::mem::take(&mut self.pending);
        let after = self.sel();
        self.redo.clear();
        self.open = kind != StepKind::Other;
        if merge
            && let Some(last) = self.undo.last_mut()
            && last.kind == kind
            && last.after == before
        {
            for s in splices {
                push_splice(&mut last.splices, s);
            }
            last.after = after;
            return;
        }
        self.undo.push(Step {
            splices,
            before,
            after,
            kind,
        });
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
    }

    /// Löscht die Auswahl (ohne Schritt abzuschließen) und gibt die Cursorposition zurück.
    fn delete_selection(&mut self) -> Pos {
        if !self.has_selection() {
            return self.head;
        }
        let (from, to) = self.selection();
        let p = self.delete_range(from, to);
        self.set_cursor(p);
        p
    }

    fn delete_range(&mut self, from: Pos, to: Pos) -> Pos {
        if from >= to {
            return from;
        }
        let (fb, lb) = (from.block, to.block);
        let first = self.doc.blocks[fb].clone();
        if fb == lb {
            return match first.runs() {
                Some(runs) => {
                    let new = first.with_runs(remove_runs(runs, from.offset, to.offset));
                    self.splice(fb..fb + 1, vec![new]);
                    from
                }
                None => self.remove_block(fb),
            };
        }
        let last = self.doc.blocks[lb].clone();
        let left = match first.runs() {
            Some(runs) => Some(first.with_runs(split_runs(runs, from.offset).0)),
            None => (from.offset > 0).then(|| first.clone()),
        };
        let right = match last.runs() {
            Some(runs) => Some(last.with_runs(split_runs(runs, to.offset).1)),
            None => (to.offset == 0).then(|| last.clone()),
        };
        let (out, cursor) = match (left, right) {
            (Some(l), Some(r)) if !l.is_atomic() && !r.is_atomic() => {
                let runs = concat(
                    l.runs().map(<[Run]>::to_vec).unwrap_or_default(),
                    r.runs().map(<[Run]>::to_vec).unwrap_or_default(),
                );
                (vec![l.with_runs(runs)], from)
            }
            (l, r) => {
                let mut out = Vec::new();
                let mut cursor = Pos::new(fb, 0);
                if let Some(l) = l {
                    cursor = Pos::new(fb, l.len());
                    out.push(l);
                }
                if let Some(r) = r {
                    out.push(r);
                }
                (out, cursor)
            }
        };
        let removed_all = out.is_empty();
        self.splice(fb..lb + 1, out);
        if removed_all {
            return self.after_removal(fb);
        }
        cursor
    }

    fn remove_block(&mut self, b: usize) -> Pos {
        self.splice(b..b + 1, Vec::new());
        self.after_removal(b)
    }

    /// Cursor, nachdem ab `b` Blöcke verschwunden sind; ein leeres Dokument bekommt einen
    /// leeren Absatz.
    fn after_removal(&mut self, b: usize) -> Pos {
        if self.doc.blocks.is_empty() {
            self.splice(0..0, vec![Block::paragraph("")]);
            return Pos::default();
        }
        if b < self.doc.blocks.len() {
            Pos::new(b, 0)
        } else {
            let p = b - 1;
            Pos::new(p, self.doc.len(p))
        }
    }

    /// Verbindet die Textblöcke `b` und `b + 1`; Art und Rolle von `b` bleiben.
    fn join(&mut self, b: usize) -> Pos {
        let first = self.doc.blocks[b].clone();
        let second = &self.doc.blocks[b + 1];
        let len = first.len();
        let runs = concat(
            first.runs().map(<[Run]>::to_vec).unwrap_or_default(),
            second.runs().map(<[Run]>::to_vec).unwrap_or_default(),
        );
        let new = first.with_runs(runs);
        self.splice(b..b + 2, vec![new]);
        Pos::new(b, len)
    }

    /// Text im Block an `at` einfügen; vor oder hinter einem Bild entsteht ein neuer Absatz.
    fn insert_inline(&mut self, at: Pos, text: &str, style: &Style) -> Pos {
        let b = at.block;
        let block = &self.doc.blocks[b];
        match block.runs() {
            Some(runs) => {
                let new = block.with_runs(insert_runs(runs, at.offset, text, style));
                self.splice(b..b + 1, vec![new]);
                Pos::new(b, at.offset + text.len())
            }
            None => {
                let idx = if at.offset == 0 { b } else { b + 1 };
                let new = Block::text(Kind::Paragraph, vec![Run::new(text, style.clone())]);
                self.splice(idx..idx, vec![new]);
                Pos::new(idx, text.len())
            }
        }
    }

    /// Blöcke an `at` einfügen; gibt die Position hinter dem Eingefügten zurück.
    fn insert_blocks(&mut self, at: Pos, new: Vec<Block>) -> Pos {
        let Some(last_new) = new.last() else {
            return at;
        };
        let b = at.block;
        let target = self.doc.blocks[b].clone();
        let Some(runs) = target.runs() else {
            let idx = if at.offset == 0 { b } else { b + 1 };
            let n = new.len();
            let end = if last_new.is_atomic() {
                1
            } else {
                last_new.len()
            };
            self.splice(idx..idx, new);
            return Pos::new(idx + n - 1, end);
        };
        let (left, right) = split_runs(runs, at.offset);
        let n = new.len();
        let mut iter = new.into_iter();
        let Some(first) = iter.next() else {
            return at;
        };
        if n == 1
            && let Some(fr) = first.runs()
        {
            let len = first.len();
            let merged = concat(concat(left, fr.iter().cloned()), right);
            let new = target.with_runs(merged);
            self.splice(b..b + 1, vec![new]);
            return Pos::new(b, at.offset + len);
        }
        let mut out = Vec::new();
        match first.runs() {
            Some(fr) => out.push(target.with_runs(concat(left, fr.iter().cloned()))),
            None => {
                if !left.is_empty() {
                    out.push(target.with_runs(left));
                }
                out.push(first);
            }
        }
        let mut rest: Vec<Block> = iter.collect();
        let end;
        match rest.pop() {
            None => {
                // Nur ein Bild: dahinter der Rest des Blocks.
                end = Pos::new(b + out.len() - 1, 1);
                out.push(target.with_runs(right));
            }
            Some(last) => {
                out.extend(rest);
                match last.runs() {
                    Some(lr) => {
                        let len = last.len();
                        out.push(last.with_runs(concat(lr.to_vec(), right)));
                        end = Pos::new(b + out.len() - 1, len);
                    }
                    None => {
                        out.push(last);
                        end = Pos::new(b + out.len() - 1, 1);
                        out.push(target.with_runs(right));
                    }
                }
            }
        }
        self.splice(b..b + 1, out);
        end
    }

    /// `- `, `* `, `1. `, `> `, `# ` am Anfang eines Absatzes.
    fn block_shortcut(&mut self) {
        let h = self.head;
        let block = &self.doc.blocks[h.block];
        if block.kind() != Some(Kind::Paragraph) {
            return;
        }
        let text = block.plain();
        let kind = match &text[..h.offset.min(text.len())] {
            "- " | "* " => Kind::Bullet,
            "1. " => Kind::Number,
            "> " => Kind::Quote,
            "# " => Kind::Heading,
            _ => return,
        };
        let Some(runs) = block.runs() else {
            return;
        };
        let rest = split_runs(runs, h.offset).1;
        let new = block.with_runs(rest).with_kind(kind, 0);
        let before = self.sel();
        self.splice(h.block..h.block + 1, vec![new]);
        self.set_cursor(Pos::new(h.block, 0));
        self.commit(before, StepKind::Other, false);
    }

    /// `**fett**` und `*kursiv*` beim Tippen des schließenden Sterns.
    fn inline_shortcut(&mut self) {
        let h = self.head;
        let block = &self.doc.blocks[h.block];
        let Some(runs) = block.runs() else {
            return;
        };
        let text = block.plain();
        let Some((open, n)) = inline_marker(&text[..h.offset.min(text.len())]) else {
            return;
        };
        let mark = if n == 2 { Mark::Bold } else { Mark::Italic };
        let close = h.offset - n;
        let runs = remove_runs(runs, close, h.offset);
        let runs = remove_runs(&runs, open, open + n);
        let end = close - n;
        let runs = restyle_runs(&runs, open, end, &|s| s.set(mark, true));
        let new = block.with_runs(runs);
        let before = self.sel();
        self.splice(h.block..h.block + 1, vec![new]);
        self.set_cursor(Pos::new(h.block, end));
        self.commit(before, StepKind::Other, false);
        let mut style = self.typing_style();
        style.set(mark, false);
        self.typing = Some(style);
    }
}

#[cfg(test)]
mod tests;
