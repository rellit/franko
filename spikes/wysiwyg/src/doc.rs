//! Dokumentmodell ohne I/O: Blöcke mit Inline-Läufen, Positionen, Operationen, Rückgängig,
//! HTML- und Textausgabe. So, wie es später in `franko-core` liegen könnte.

use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub link: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    Bold,
    Italic,
    Underline,
    Strike,
}

impl Style {
    fn get(&self, f: Flag) -> bool {
        match f {
            Flag::Bold => self.bold,
            Flag::Italic => self.italic,
            Flag::Underline => self.underline,
            Flag::Strike => self.strike,
        }
    }
    fn set(&mut self, f: Flag, on: bool) {
        match f {
            Flag::Bold => self.bold = on,
            Flag::Italic => self.italic = on,
            Flag::Underline => self.underline = on,
            Flag::Strike => self.strike = on,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Paragraph,
    Heading,
    Bullet,
    Number,
    Quote,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub style: Style,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Text {
        kind: Kind,
        runs: Vec<Run>,
    },
    /// Bild: Kennung der Bilddaten, gewählte Breite, natürliche Größe.
    Image {
        image: usize,
        width: f32,
        natural: (u32, u32),
    },
}

/// Ein Block mit Kennung: Jede Änderung vergibt eine neue `id`, das Widget legt nur Blöcke mit
/// neuer `id` neu aus.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub id: u64,
    pub content: Content,
}

/// Position: Block und Byte-Versatz im Text des Blocks (bei Bildern 0 = davor, 1 = dahinter).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    pub block: usize,
    pub offset: usize,
}

impl Pos {
    pub fn new(block: usize, offset: usize) -> Self {
        Pos { block, offset }
    }
}

#[derive(Clone)]
struct Snapshot {
    blocks: Vec<Block>,
    anchor: Pos,
    head: Pos,
}

pub struct Doc {
    pub blocks: Vec<Block>,
    pub anchor: Pos,
    pub head: Pos,
    /// Stil für die nächste Eingabe (Strg+B ohne Auswahl).
    pub typing: Option<Style>,
    /// IME-Komposition, noch nicht übernommen.
    pub preedit: Option<String>,
    next_id: u64,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
}

pub fn text_block(kind: Kind, runs: &[(&str, Style)]) -> Content {
    Content::Text {
        kind,
        runs: runs
            .iter()
            .map(|(t, s)| Run {
                text: (*t).to_owned(),
                style: s.clone(),
            })
            .collect(),
    }
}

impl Doc {
    pub fn new(contents: Vec<Content>) -> Self {
        let mut doc = Doc {
            blocks: Vec::new(),
            anchor: Pos::default(),
            head: Pos::default(),
            typing: None,
            preedit: None,
            next_id: 1,
            undo: Vec::new(),
            redo: Vec::new(),
        };
        for c in contents {
            let id = doc.fresh();
            doc.blocks.push(Block { id, content: c });
        }
        if doc.blocks.is_empty() {
            let id = doc.fresh();
            doc.blocks.push(Block {
                id,
                content: Content::Text {
                    kind: Kind::Paragraph,
                    runs: Vec::new(),
                },
            });
        }
        doc
    }

    fn fresh(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    fn touch(&mut self, b: usize) {
        let id = self.fresh();
        self.blocks[b].id = id;
    }

    pub fn text(&self, b: usize) -> String {
        match &self.blocks[b].content {
            Content::Text { runs, .. } => runs.iter().map(|r| r.text.as_str()).collect(),
            Content::Image { .. } => String::new(),
        }
    }

    pub fn len(&self, b: usize) -> usize {
        match &self.blocks[b].content {
            Content::Text { runs, .. } => runs.iter().map(|r| r.text.len()).sum(),
            Content::Image { .. } => 1,
        }
    }

    pub fn is_image(&self, b: usize) -> bool {
        matches!(self.blocks[b].content, Content::Image { .. })
    }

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

    pub fn end(&self) -> Pos {
        let b = self.blocks.len() - 1;
        Pos::new(b, self.len(b))
    }

    fn save(&mut self) {
        self.undo.push(Snapshot {
            blocks: self.blocks.clone(),
            anchor: self.anchor,
            head: self.head,
        });
        self.redo.clear();
    }

    pub fn undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            self.redo.push(Snapshot {
                blocks: std::mem::take(&mut self.blocks),
                anchor: self.anchor,
                head: self.head,
            });
            self.restore(s);
        }
    }

    pub fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.undo.push(Snapshot {
                blocks: std::mem::take(&mut self.blocks),
                anchor: self.anchor,
                head: self.head,
            });
            self.restore(s);
        }
    }

    fn restore(&mut self, s: Snapshot) {
        self.blocks = s.blocks;
        self.anchor = s.anchor;
        self.head = s.head;
        // Alle Blöcke neu auslegen (Kennungen könnten sonst mit Zwischenständen kollidieren).
        for b in 0..self.blocks.len() {
            self.touch(b);
        }
    }

    pub fn move_to(&mut self, to: Pos, extend: bool) {
        self.head = to;
        if !extend {
            self.anchor = to;
        }
        self.typing = None;
    }

    /// Stil an einer Position: der des Zeichens davor (am Blockanfang der des ersten).
    pub fn style_at(&self, p: Pos) -> Style {
        let Content::Text { runs, .. } = &self.blocks[p.block].content else {
            return Style::default();
        };
        let mut at = 0;
        for r in runs {
            let end = at + r.text.len();
            if p.offset > at && p.offset <= end {
                return r.style.clone();
            }
            at = end;
        }
        runs.first().map(|r| r.style.clone()).unwrap_or_default()
    }

    /// Läufe so teilen, dass an `offset` eine Grenze liegt; gibt den Index des Laufs ab `offset`.
    fn split_at(runs: &mut Vec<Run>, offset: usize) -> usize {
        let mut at = 0;
        for i in 0..runs.len() {
            let len = runs[i].text.len();
            if offset == at {
                return i;
            }
            if offset < at + len {
                let tail = runs[i].text.split_off(offset - at);
                let style = runs[i].style.clone();
                runs.insert(i + 1, Run { text: tail, style });
                return i + 1;
            }
            at += len;
        }
        runs.len()
    }

    fn normalize(runs: &mut Vec<Run>) {
        runs.retain(|r| !r.text.is_empty());
        let mut i = 1;
        while i < runs.len() {
            if runs[i].style == runs[i - 1].style {
                let t = runs.remove(i).text;
                runs[i - 1].text.push_str(&t);
            } else {
                i += 1;
            }
        }
    }

    fn runs_mut(&mut self, b: usize) -> Option<&mut Vec<Run>> {
        match &mut self.blocks[b].content {
            Content::Text { runs, .. } => Some(runs),
            Content::Image { .. } => None,
        }
    }

    /// Entfernt die Auswahl; Cursor danach am Anfang.
    fn delete_range(&mut self, from: Pos, to: Pos) {
        if from == to {
            return;
        }
        // Bilder ganz im Bereich fallen weg; Textblöcke am Rand werden gekürzt und verbunden.
        let tail = self.cut_tail(to);
        let first_is_image = self.is_image(from.block);
        let removed_start = if first_is_image {
            from.block
        } else {
            from.block + 1
        };
        let mut last = to.block;
        if from.block == to.block && first_is_image {
            last = from.block;
        }
        let last_is_image = self.is_image(to.block);
        if removed_start <= last {
            self.blocks.drain(removed_start..=last);
        }
        if first_is_image
            && last_is_image
            && from.block < self.blocks.len()
            && !self.is_image(from.block)
        {
            // Nur Bilder entfernt: Cursor an den Anfang des folgenden Textblocks.
            self.anchor = Pos::new(from.block, 0);
        } else if first_is_image {
            let id = self.fresh();
            let kind = Kind::Paragraph;
            self.blocks.insert(
                from.block,
                Block {
                    id,
                    content: Content::Text { kind, runs: tail },
                },
            );
            self.anchor = Pos::new(from.block, 0);
        } else {
            let runs = self.runs_mut(from.block).expect("Textblock");
            let i = Self::split_at(runs, from.offset);
            runs.truncate(i);
            runs.extend(tail);
            Self::normalize(runs);
            self.touch(from.block);
            self.anchor = from;
        }
        self.head = self.anchor;
    }

    /// Läufe ab `to` (in Block `to.block`); bei Bildern leer.
    fn cut_tail(&mut self, to: Pos) -> Vec<Run> {
        match self.runs_mut(to.block) {
            Some(runs) => {
                let mut copy = runs.clone();
                let i = Self::split_at(&mut copy, to.offset);
                copy.split_off(i)
            }
            None => Vec::new(),
        }
    }

    pub fn insert(&mut self, text: &str) {
        self.save();
        let (from, to) = self.selection();
        let style = self.typing.take().unwrap_or_else(|| self.style_at(from));
        self.delete_range(from, to);
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                self.split_block();
            }
            self.insert_plain(line, style.clone());
        }
    }

    fn insert_plain(&mut self, text: &str, style: Style) {
        if text.is_empty() {
            return;
        }
        let p = self.head;
        if self.is_image(p.block) {
            return;
        }
        let runs = self.runs_mut(p.block).expect("Textblock");
        let i = Self::split_at(runs, p.offset);
        runs.insert(
            i,
            Run {
                text: text.to_owned(),
                style,
            },
        );
        Self::normalize(runs);
        self.touch(p.block);
        self.head = Pos::new(p.block, p.offset + text.len());
        self.anchor = self.head;
    }

    /// Enter: Block am Cursor teilen. Ein leerer Listenpunkt wird zum Absatz.
    pub fn enter(&mut self) {
        self.save();
        let (from, to) = self.selection();
        self.delete_range(from, to);
        if let Content::Text { kind, runs } = &mut self.blocks[self.head.block].content
            && matches!(kind, Kind::Bullet | Kind::Number | Kind::Quote)
            && runs.is_empty()
        {
            *kind = Kind::Paragraph;
            self.touch(self.head.block);
            return;
        }
        self.split_block();
    }

    fn split_block(&mut self) {
        let p = self.head;
        let (kind, tail) = match &mut self.blocks[p.block].content {
            Content::Text { kind, runs } => {
                let i = Self::split_at(runs, p.offset);
                let tail = runs.split_off(i);
                let next = if *kind == Kind::Heading {
                    Kind::Paragraph
                } else {
                    *kind
                };
                (next, tail)
            }
            Content::Image { .. } => (Kind::Paragraph, Vec::new()),
        };
        self.touch(p.block);
        let id = self.fresh();
        let at = if self.is_image(p.block) && p.offset == 0 {
            p.block
        } else {
            p.block + 1
        };
        self.blocks.insert(
            at,
            Block {
                id,
                content: Content::Text { kind, runs: tail },
            },
        );
        self.head = Pos::new(at, 0);
        self.anchor = self.head;
    }

    pub fn backspace(&mut self) {
        self.save();
        let (from, to) = self.selection();
        if from != to {
            self.delete_range(from, to);
            return;
        }
        let p = self.head;
        if p.offset > 0 && !self.is_image(p.block) {
            let start = prev_grapheme(&self.text(p.block), p.offset);
            self.delete_range(Pos::new(p.block, start), p);
        } else if p.block > 0 {
            let prev = p.block - 1;
            if self.is_image(prev) {
                self.blocks.remove(prev);
                self.head = Pos::new(prev, 0);
                self.anchor = self.head;
            } else if let Content::Text { kind, .. } = &mut self.blocks[p.block].content
                && *kind != Kind::Paragraph
            {
                // Erst die Listen-/Zitatform lösen, wie in gängigen Editoren.
                *kind = Kind::Paragraph;
                self.touch(p.block);
            } else {
                let end = Pos::new(prev, self.len(prev));
                self.delete_range(end, p);
            }
        }
    }

    pub fn delete(&mut self) {
        let (from, to) = self.selection();
        if from != to {
            self.save();
            self.delete_range(from, to);
            return;
        }
        let p = self.head;
        let len = self.len(p.block);
        if p.offset < len {
            self.save();
            let next = next_grapheme(&self.text(p.block), p.offset);
            self.delete_range(p, Pos::new(p.block, next));
        } else if p.block + 1 < self.blocks.len() {
            self.save();
            self.delete_range(p, Pos::new(p.block + 1, 0));
        }
    }

    /// Strg+B usw.: Auswahl formatieren (alles an → aus, sonst an); ohne Auswahl für die nächste
    /// Eingabe.
    pub fn toggle(&mut self, f: Flag) {
        let (from, to) = self.selection();
        if from == to {
            let mut s = self.typing.clone().unwrap_or_else(|| self.style_at(from));
            let on = !s.get(f);
            s.set(f, on);
            self.typing = Some(s);
            return;
        }
        self.save();
        let all = (from.block..=to.block).all(|b| {
            self.selected_runs(b, from, to)
                .iter()
                .all(|r| r.style.get(f))
        });
        for b in from.block..=to.block {
            let (s, e) = self.block_range(b, from, to);
            let Some(runs) = self.runs_mut(b) else {
                continue;
            };
            let i = Self::split_at(runs, s);
            let j = Self::split_at(runs, e);
            for r in &mut runs[i..j] {
                r.style.set(f, !all);
            }
            Self::normalize(runs);
            self.touch(b);
        }
    }

    pub fn set_kind(&mut self, new: Kind) {
        self.save();
        let (from, to) = self.selection();
        for b in from.block..=to.block {
            if let Content::Text { kind, .. } = &mut self.blocks[b].content {
                *kind = if *kind == new { Kind::Paragraph } else { new };
            }
            self.touch(b);
        }
    }

    fn block_range(&self, b: usize, from: Pos, to: Pos) -> (usize, usize) {
        let s = if b == from.block { from.offset } else { 0 };
        let e = if b == to.block {
            to.offset
        } else {
            self.len(b)
        };
        (s, e)
    }

    fn selected_runs(&self, b: usize, from: Pos, to: Pos) -> Vec<Run> {
        let (s, e) = self.block_range(b, from, to);
        let Content::Text { runs, .. } = &self.blocks[b].content else {
            return Vec::new();
        };
        let mut copy = runs.clone();
        let i = Self::split_at(&mut copy, s);
        let j = Self::split_at(&mut copy, e);
        copy[i..j].to_vec()
    }

    pub fn insert_image(&mut self, image: usize, natural: (u32, u32), width: f32) {
        self.save();
        let (from, to) = self.selection();
        self.delete_range(from, to);
        if self.head.offset > 0 {
            self.split_block();
        }
        let id = self.fresh();
        let at = self.head.block;
        self.blocks.insert(
            at,
            Block {
                id,
                content: Content::Image {
                    image,
                    width,
                    natural,
                },
            },
        );
        self.anchor = Pos::new(at, 0);
        self.head = Pos::new(at, 1);
    }

    /// Bildbreite setzen (beim Ziehen am Griff). Rückgängig fasst ein Ziehen zusammen:
    /// `start` = erster Schritt.
    pub fn resize_image(&mut self, b: usize, w: f32, start: bool) {
        if start {
            self.save();
        }
        if let Content::Image { width, .. } = &mut self.blocks[b].content {
            *width = w.round();
        }
        self.touch(b);
    }

    pub fn select_all(&mut self) {
        self.anchor = Pos::default();
        self.head = self.end();
    }

    /// Auswahl als Text (für die Zwischenablage).
    pub fn selected_text(&self) -> String {
        let (from, to) = self.selection();
        let mut out = Vec::new();
        for b in from.block..=to.block {
            let (s, e) = self.block_range(b, from, to);
            if self.is_image(b) {
                out.push("[Bild]".to_owned());
            } else {
                out.push(self.text(b)[s..e].to_owned());
            }
        }
        out.join("\n")
    }

    pub fn to_html(&self) -> String {
        let mut html = String::new();
        let mut list: Option<Kind> = None;
        for block in &self.blocks {
            let kind = match &block.content {
                Content::Text { kind, .. } => Some(*kind),
                Content::Image { .. } => None,
            };
            let is_list = matches!(kind, Some(Kind::Bullet | Kind::Number));
            if list.is_some() && (!is_list || list != kind) {
                html.push_str(if list == Some(Kind::Bullet) {
                    "</ul>"
                } else {
                    "</ol>"
                });
                list = None;
            }
            if is_list && list.is_none() {
                html.push_str(if kind == Some(Kind::Bullet) {
                    "<ul>"
                } else {
                    "<ol>"
                });
                list = kind;
            }
            match &block.content {
                Content::Image { image, width, .. } => html.push_str(&format!(
                    "<p><img src=\"cid:bild-{image}\" width=\"{w}\" style=\"width:{w}px;max-width:100%;height:auto\" alt=\"\"></p>",
                    w = *width as u32
                )),
                Content::Text { kind, runs } => {
                    let (open, close) = match kind {
                        Kind::Paragraph => ("<p>", "</p>"),
                        Kind::Heading => ("<h2>", "</h2>"),
                        Kind::Bullet | Kind::Number => ("<li>", "</li>"),
                        Kind::Quote => (
                            "<blockquote style=\"margin:0 0 0 .8ex;border-left:2px solid #ccc;padding-left:1ex\">",
                            "</blockquote>",
                        ),
                    };
                    html.push_str(open);
                    if runs.is_empty() {
                        html.push_str("<br>");
                    }
                    for r in runs {
                        let mut t = escape(&r.text);
                        if r.style.strike {
                            t = format!("<s>{t}</s>");
                        }
                        if r.style.underline {
                            t = format!("<u>{t}</u>");
                        }
                        if r.style.italic {
                            t = format!("<em>{t}</em>");
                        }
                        if r.style.bold {
                            t = format!("<strong>{t}</strong>");
                        }
                        if let Some(href) = &r.style.link {
                            t = format!("<a href=\"{}\">{t}</a>", escape(href));
                        }
                        html.push_str(&t);
                    }
                    html.push_str(close);
                }
            }
        }
        if let Some(k) = list {
            html.push_str(if k == Kind::Bullet { "</ul>" } else { "</ol>" });
        }
        html
    }

    pub fn to_plain(&self) -> String {
        let mut out = Vec::new();
        let mut n = 0;
        for (b, block) in self.blocks.iter().enumerate() {
            match &block.content {
                Content::Image { image, .. } => out.push(format!("[Bild {image}]")),
                Content::Text { kind, .. } => {
                    let t = self.text(b);
                    n = if *kind == Kind::Number { n + 1 } else { 0 };
                    out.push(match kind {
                        Kind::Bullet => format!("- {t}"),
                        Kind::Number => format!("{n}. {t}"),
                        Kind::Quote => format!("> {t}"),
                        _ => t,
                    });
                }
            }
        }
        out.join("\n")
    }
}

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn prev_grapheme(text: &str, offset: usize) -> usize {
    text[..offset]
        .grapheme_indices(true)
        .next_back()
        .map(|(i, _)| i)
        .unwrap_or(0)
}

pub fn next_grapheme(text: &str, offset: usize) -> usize {
    text[offset..]
        .graphemes(true)
        .next()
        .map(|g| offset + g.len())
        .unwrap_or(offset)
}

/// Wortanfang links von `offset` (Strg+Links).
pub fn prev_word(text: &str, offset: usize) -> usize {
    let mut last = 0;
    for (i, w) in text.split_word_bound_indices() {
        if i >= offset {
            break;
        }
        if !w.trim().is_empty() {
            last = i;
        }
    }
    last
}

/// Wortende rechts von `offset` (Strg+Rechts).
pub fn next_word(text: &str, offset: usize) -> usize {
    for (i, w) in text.split_word_bound_indices() {
        let end = i + w.len();
        if end > offset && !w.trim().is_empty() {
            return end;
        }
    }
    text.len()
}
