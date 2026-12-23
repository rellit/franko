//! WYSIWYG-Editor für den Modus *Formatiert* (M16, ADR 0021).
//!
//! Das Widget zeichnet einen [`Editor`] aus `franko_core::richtext` mit einem Iced-`Paragraph`
//! (cosmic-text) je Textblock und übersetzt Maus, Tastatur und Eingabemethode in [`Action`]s
//! mit fertig aufgelösten Positionen. Das Modell bleibt rein; Auslegen, Treffer, Cursor-
//! bewegung, Bildlauf und alle Iced-Interna liegen in diesem Modul.
//!
//! - Ausgelegt wird je Block, gecacht nach Block-ID: Jede Änderung gibt einem Block eine neue
//!   ID, unveränderte Blöcke kommen aus dem Cache. Lange Mails legt das Widget schrittweise aus,
//!   den sichtbaren Ausschnitt zuerst ([`BUDGET`] weitere Blöcke je Durchgang).
//! - Der Bildlauf gehört dem Widget; nach jeder Cursorbewegung bleibt der Cursor sichtbar.
//! - Zwischenablage, Links, Kontextmenü und Senden meldet das Widget nur; die Anwendung führt
//!   sie aus. Was ohne Fenster geht, erledigt [`apply`].

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::time::{Duration, Instant};

use franko_core::richtext::{self, Content, Document, Editor, Kind, Mark, Pos, Role};
use iced::advanced::graphics::text::cosmic_text;
use iced::advanced::image::{self as adv_image, Renderer as _};
use iced::advanced::input_method::{self, InputMethod, Preedit, Purpose};
use iced::advanced::layout::{self, Layout};
use iced::advanced::mouse::{Click, click};
use iced::advanced::renderer::{self, Quad, Renderer as _};
use iced::advanced::text::{self, Paragraph as _, Renderer as _, Span};
use iced::advanced::widget::{Id, Operation, Tree, Widget, operation, tree};
use iced::advanced::{Clipboard, Shell};
use iced::alignment::Vertical;
use iced::font::{Style as FontStyle, Weight};
use iced::keyboard::{self, Key, key::Named};
use iced::widget::image::Handle;
use iced::{
    Background, Border, Color, Element, Event, Font, Length, Padding, Pixels, Point, Rectangle,
    Renderer, Size, Theme, Vector, mouse, window,
};

use super::scroll_grip;
use crate::theme::Palette;

type Para = <Renderer as text::Renderer>::Paragraph;

/// Zeilenhöhe relativ zur Schriftgröße.
pub const LINE: f32 = 1.45;
/// So viele Blöcke außerhalb des sichtbaren Ausschnitts legt ein Durchgang höchstens aus.
pub const BUDGET: usize = 200;
/// Über und unter dem sichtbaren Ausschnitt wird sofort ausgelegt (logische Pixel).
const AHEAD: f32 = 600.0;
/// Seitenlänge des Ziehgriffs an Bildern.
const HANDLE: f32 = 10.0;
/// Abstand des Cursors zum Rand, wenn er sichtbar gehalten wird.
const MARGIN: f32 = 8.0;
/// Mausrad: Pixel je Zeile.
const WHEEL_LINE: f32 = 40.0;
/// Blinkdauer des Cursors.
const BLINK: Duration = Duration::from_millis(500);
/// Höchstens so viele Zeichen zeigt der Ersatz für ein Original, solange Blitz nichts liefert.
const ORIGINAL_PREVIEW: usize = 4000;

/// Was im Editor passiert ist, mit fertig aufgelösten Positionen.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Cursor setzen; `true` erweitert die Auswahl.
    Move(Pos, bool),
    /// Auswahl von–bis (Bild oder Original angeklickt).
    Select(Pos, Pos),
    /// Doppelklick.
    SelectWord(Pos),
    /// Dreifachklick.
    SelectBlock(Pos),
    SelectAll,
    /// Getippter oder von der Eingabemethode übernommener Text.
    Type(String),
    Enter,
    Backspace,
    Delete,
    Toggle(Mark),
    /// Tab / Umschalt+Tab in Listen.
    Indent(bool),
    Undo,
    Redo,
    /// Komposition der Eingabemethode (noch nicht übernommen).
    Preedit(Option<String>),
    /// Bild in Block `b` auf Breite; `true` beim ersten Schritt eines Ziehens.
    Resize(usize, u32, bool),
    Copy,
    Cut,
    Paste,
    /// Strg+K.
    Link,
    /// Strg+Enter.
    Send,
    /// Rechtsklick: Position im Text und Punkt im Widget (für das Menü).
    Context(Pos, Point),
    /// Breite des Textbereichs – Originale werden dafür ausgelegt.
    Width(f32),
}

/// Ergebnis von [`apply`].
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Nur Cursor oder Auswahl.
    Moved,
    /// Der Text (oder der Stil für die nächste Eingabe) hat sich geändert.
    Changed,
    /// Braucht die Anwendung: Zwischenablage, Link, Senden, Kontextmenü, Breite.
    App(Action),
}

/// Wendet eine Aktion an, die ohne Fenster auskommt.
pub fn apply(editor: &mut Editor, action: Action) -> Outcome {
    match action {
        Action::Move(p, extend) => editor.move_to(p, extend),
        Action::Select(a, h) => editor.select(a, h),
        Action::SelectWord(p) => editor.select_word(p),
        Action::SelectBlock(p) => editor.select_block(p),
        Action::SelectAll => editor.select_all(),
        Action::Type(t) => {
            editor.type_text(&t);
            return Outcome::Changed;
        }
        Action::Enter => {
            editor.enter();
            return Outcome::Changed;
        }
        Action::Backspace => {
            editor.backspace();
            return Outcome::Changed;
        }
        Action::Delete => {
            editor.delete();
            return Outcome::Changed;
        }
        Action::Toggle(m) => {
            editor.toggle(m);
            return Outcome::Changed;
        }
        Action::Indent(more) => {
            editor.indent(more);
            return Outcome::Changed;
        }
        Action::Undo => {
            editor.undo();
            return Outcome::Changed;
        }
        Action::Redo => {
            editor.redo();
            return Outcome::Changed;
        }
        Action::Preedit(t) => {
            editor.set_preedit(t);
            return Outcome::Changed;
        }
        Action::Resize(b, w, start) => {
            editor.resize_image(b, w, start);
            return Outcome::Changed;
        }
        other => return Outcome::App(other),
    }
    Outcome::Moved
}

/// Farben des Editors (aus den Design-Tokens).
#[derive(Debug, Clone, Copy)]
pub struct Colors {
    pub text: Color,
    /// Listenzeichen, Ersatztext eines Originals.
    pub secondary: Color,
    pub placeholder: Color,
    pub link: Color,
    /// Cursor, Rahmen und Griff eines gewählten Bilds.
    pub accent: Color,
    pub on_accent: Color,
    pub selection: Color,
    /// Zitatbalken.
    pub quote: Color,
    /// Wellenlinie unter Fehlerwörtern.
    pub spell: Color,
    /// Fläche für ein Bild, das (noch) fehlt.
    pub missing: Color,
    pub grip: scroll_grip::Colors,
}

impl Colors {
    pub fn from_palette(p: &Palette) -> Self {
        Self {
            text: p.text,
            secondary: p.text_secondary,
            placeholder: p.text_tertiary,
            link: p.accent_text,
            accent: p.accent,
            on_accent: p.on_accent,
            selection: p.selection,
            quote: p.border,
            spell: p.danger,
            missing: p.field,
            grip: scroll_grip::Colors {
                grip: p.border,
                active: p.text_tertiary,
            },
        }
    }
}

/// Von Blitz ausgelegtes Original (Kacheln wie in der Leseansicht).
#[derive(Debug, Clone, Default)]
pub struct OriginalView {
    /// Breite, für die ausgelegt wurde.
    pub width: f32,
    /// Breite der Kacheln; breiter als `width`, wenn das Original über den Rand ragt (wird
    /// abgeschnitten).
    pub content_width: f32,
    pub height: f32,
    pub tiles: BTreeMap<u32, Handle>,
}

/// Schlüssel eines Originals in der Tabelle der Ansichten.
pub fn original_key(html: &str) -> u64 {
    let mut h = DefaultHasher::new();
    html.hash(&mut h);
    h.finish()
}

/// Maße, abgeleitet von der Schriftgröße.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Metrics {
    size: f32,
    line: f32,
    heading: f32,
    indent: f32,
    quote: f32,
    bar: f32,
    above: f32,
    below: f32,
}

impl Metrics {
    fn new(size: f32) -> Self {
        Self {
            size,
            line: size * LINE,
            heading: (size * 1.3).round(),
            indent: (size * 1.7).round(),
            quote: (size * 1.1).round(),
            bar: (size * 0.3).round(),
            above: (size * 0.6).round(),
            below: (size * 0.25).round(),
        }
    }

    fn text_size(&self, kind: Kind) -> f32 {
        if kind == Kind::Heading {
            self.heading
        } else {
            self.size
        }
    }

    /// Linker Einzug eines Textblocks.
    fn x(&self, kind: Kind, level: u8) -> f32 {
        match kind {
            Kind::Bullet | Kind::Number => self.indent * (f32::from(level) + 1.0),
            Kind::Quote => self.quote,
            Kind::Paragraph | Kind::Heading => 0.0,
        }
    }

    /// Geschätzte Höhe eines noch nicht ausgelegten Textblocks.
    fn estimate(&self, kind: Kind, chars: usize, width: f32) -> f32 {
        let size = self.text_size(kind);
        let per_line = (width / (size * 0.55)).max(1.0);
        (chars as f32 / per_line).ceil().max(1.0) * size * LINE
    }
}

/// Unterstreichen/Durchstreichen je Span.
#[derive(Debug, Clone, Copy, Default)]
struct Decor {
    under: bool,
    strike: bool,
    link: bool,
}

struct Built {
    para: Para,
    decor: Vec<Decor>,
}

#[derive(Default)]
struct Cache {
    width: f32,
    size: f32,
    link: Option<Color>,
    font: Option<Font>,
    built: HashMap<u64, Built>,
}

/// Ausgelegter Block, Koordinaten im Inhalt (ohne Innenabstand und Bildlauf).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Laid {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Laid {
    fn rect(&self) -> Rectangle {
        Rectangle::new(Point::new(self.x, self.y), Size::new(self.w, self.h))
    }
}

#[derive(Debug, Clone, Copy, Default)]
enum Drag {
    #[default]
    None,
    Select,
    Resize {
        block: usize,
        start_w: f32,
        start_x: f32,
        first: bool,
    },
    /// Griff der Bildlaufleiste, Abstand des Zeigers zu seiner Oberkante.
    Scroll(f32),
}

#[derive(Debug, Clone)]
struct Focus {
    updated_at: Instant,
    now: Instant,
    window: bool,
}

impl Focus {
    fn now() -> Self {
        let now = Instant::now();
        Self {
            updated_at: now,
            now,
            window: true,
        }
    }

    fn cursor_visible(&self) -> bool {
        self.window
            && ((self.now - self.updated_at).as_millis() / BLINK.as_millis()).is_multiple_of(2)
    }
}

#[derive(Default)]
struct State {
    cache: Cache,
    laid: Vec<Laid>,
    /// Höhe des Inhalts (ohne Innenabstand).
    height: f32,
    /// Breite des Textbereichs.
    width: f32,
    /// Sichtbare Höhe des Widgets.
    viewport: f32,
    /// Bildlauf in Pixeln.
    offset: f32,
    /// Innenabstand oben/unten (für den Bildlauf).
    pad: (f32, f32),
    /// Alle Blöcke ausgelegt.
    complete: bool,
    /// Cursor, für den der Bildlauf zuletzt angepasst wurde.
    follow: Option<(Pos, u64, usize)>,
    drag: Drag,
    goal_x: Option<f32>,
    modifiers: keyboard::Modifiers,
    focus: Option<Focus>,
    last_click: Option<Click>,
}

impl operation::Focusable for State {
    fn is_focused(&self) -> bool {
        self.focus.is_some()
    }

    fn focus(&mut self) {
        self.focus = Some(Focus::now());
    }

    fn unfocus(&mut self) {
        self.focus = None;
    }
}

/// Eingaben, die das Auslegen braucht.
struct Input<'b> {
    doc: &'b Document,
    head: Pos,
    originals: Option<&'b HashMap<u64, OriginalView>>,
    metrics: Metrics,
    font: Font,
    colors: Colors,
}

fn build(kind: Kind, runs: &[richtext::Run], width: f32, input: &Input<'_>) -> Built {
    let m = input.metrics;
    let heading = kind == Kind::Heading;
    let spans: Vec<Span<'_, (), Font>> = runs
        .iter()
        .map(|r| {
            let font = Font {
                weight: if r.style.bold || heading {
                    Weight::Semibold
                } else {
                    Weight::Normal
                },
                style: if r.style.italic {
                    FontStyle::Italic
                } else {
                    FontStyle::Normal
                },
                ..input.font
            };
            let span = Span::new(r.text.as_str()).font(font);
            if r.style.link.is_some() {
                span.color(input.colors.link)
            } else {
                span
            }
        })
        .collect();
    let decor = runs
        .iter()
        .map(|r| Decor {
            under: r.style.underline || r.style.link.is_some(),
            strike: r.style.strike,
            link: r.style.link.is_some(),
        })
        .collect();
    Built {
        para: paragraph(&spans, m.text_size(kind), width, input.font),
        decor,
    }
}

fn paragraph(spans: &[Span<'_, (), Font>], size: f32, width: f32, font: Font) -> Para {
    let empty = [Span::new("")];
    let content: &[Span<'_, (), Font>] = if spans.is_empty() { &empty } else { spans };
    Para::with_spans(text::Text {
        content,
        bounds: Size::new(width, f32::INFINITY),
        size: Pixels(size),
        line_height: text::LineHeight::Relative(LINE),
        font,
        align_x: text::Alignment::Left,
        align_y: Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::WordOrGlyph,
    })
}

/// Ersatz für ein Original, solange Blitz es nicht ausgelegt hat: seine Textfassung.
fn build_original(text: &str, width: f32, input: &Input<'_>) -> Built {
    let mut end = text.len().min(ORIGINAL_PREVIEW);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let spans = [Span::new(&text[..end]).color(input.colors.secondary)];
    Built {
        para: paragraph(&spans, input.metrics.size, width, input.font),
        decor: Vec::new(),
    }
}

impl State {
    /// Legt alle Blöcke aus; unveränderte kommen aus dem Cache, unbekannte außerhalb des
    /// sichtbaren Ausschnitts nur bis `budget` (die übrigen mit geschätzter Höhe).
    fn lay_out(&mut self, input: &Input<'_>, width: f32, mut budget: usize) {
        let m = input.metrics;
        let cache = &mut self.cache;
        if (cache.width - width).abs() > 0.5
            || cache.size != m.size
            || cache.link != Some(input.colors.link)
            || cache.font != Some(input.font)
        {
            cache.built.clear();
            cache.width = width;
            cache.size = m.size;
            cache.link = Some(input.colors.link);
            cache.font = Some(input.font);
        }
        let window = (
            self.offset - self.pad.0 - AHEAD,
            self.offset - self.pad.0 + self.viewport + AHEAD,
        );
        let doc = input.doc;
        self.laid.clear();
        self.complete = true;
        let mut alive = 0;
        let mut y = 0.0;
        for (b, block) in doc.blocks.iter().enumerate() {
            let (above, below) = if block.kind() == Some(Kind::Heading) {
                (if b == 0 { 0.0 } else { m.above }, m.below)
            } else {
                (0.0, 0.0)
            };
            y += above;
            let laid = match &block.content {
                Content::Text { kind, level, runs } => {
                    let x = m.x(*kind, *level);
                    let w = (width - x).max(m.size);
                    if let std::collections::hash_map::Entry::Vacant(slot) =
                        cache.built.entry(block.id)
                    {
                        let chars = runs.iter().map(|r| r.text.len()).sum();
                        let est = m.estimate(*kind, chars, w);
                        let near = y + est > window.0 && y < window.1;
                        if near || b == input.head.block || budget > 0 {
                            if !near && b != input.head.block {
                                budget -= 1;
                            }
                            slot.insert(build(*kind, runs, w, input));
                        }
                    }
                    let h = match cache.built.get(&block.id) {
                        Some(built) => {
                            alive += 1;
                            built
                                .para
                                .min_bounds()
                                .height
                                .max(m.text_size(*kind) * LINE)
                        }
                        None => {
                            self.complete = false;
                            let chars = runs.iter().map(|r| r.text.len()).sum();
                            m.estimate(*kind, chars, w)
                        }
                    };
                    Laid { x, y, w, h }
                }
                Content::Image {
                    natural, width: iw, ..
                } => {
                    let w = (*iw as f32).min(width).max(1.0);
                    let h = w * natural.1 as f32 / natural.0.max(1) as f32;
                    Laid { x: 0.0, y, w, h }
                }
                Content::Original { html, text } => {
                    let x = m.quote;
                    let w = (width - x).max(m.size);
                    let view = input
                        .originals
                        .and_then(|o| o.get(&original_key(html)))
                        .filter(|v| v.height > 0.0);
                    let h = match view {
                        Some(v) => v.height,
                        None => {
                            alive += 1;
                            cache
                                .built
                                .entry(block.id)
                                .or_insert_with(|| build_original(text, w, input))
                                .para
                                .min_bounds()
                                .height
                                .max(m.line)
                        }
                    };
                    Laid { x, y, w, h }
                }
            };
            y += laid.h + below;
            self.laid.push(laid);
        }
        self.height = y;
        if cache.built.len() > alive {
            let ids: HashSet<u64> = doc.blocks.iter().map(|b| b.id).collect();
            cache.built.retain(|id, _| ids.contains(id));
        }
    }

    fn built(&self, doc: &Document, b: usize) -> Option<&Built> {
        doc.blocks
            .get(b)
            .filter(|block| block.runs().is_some())
            .and_then(|block| self.cache.built.get(&block.id))
    }

    fn max_offset(&self) -> f32 {
        (self.pad.0 + self.height + self.pad.1 - self.viewport).max(0.0)
    }

    fn clamp(&mut self) {
        self.offset = self.offset.clamp(0.0, self.max_offset());
    }

    /// Punkt im Widget → Punkt im Inhalt.
    fn to_content(&self, p: Point, left: f32) -> Point {
        Point::new(p.x - left, p.y - self.pad.0 + self.offset)
    }

    /// Position unter einem Punkt im Inhalt.
    fn pos_at(&self, doc: &Document, p: Point) -> Pos {
        let Some(last) = self.laid.len().checked_sub(1) else {
            return Pos::default();
        };
        let b = self
            .laid
            .iter()
            .position(|l| p.y < l.y + l.h)
            .unwrap_or(last);
        let l = self.laid[b];
        if doc.is_atomic(b) {
            return Pos::new(b, usize::from(p.x > l.x + l.w / 2.0));
        }
        match self.built(doc, b) {
            Some(built) => Pos::new(
                b,
                hit(&built.para, Point::new(p.x - l.x, p.y - l.y), doc.len(b)),
            ),
            None => Pos::new(b, 0),
        }
    }

    /// Cursor einer Position im Inhalt.
    fn caret(&self, doc: &Document, m: &Metrics, p: Pos) -> Rectangle {
        let Some(l) = self.laid.get(p.block).copied() else {
            return Rectangle::new(Point::ORIGIN, Size::new(1.5, m.line));
        };
        if doc.is_image(p.block) {
            let x = if p.offset == 0 {
                l.x - 2.0
            } else {
                l.x + l.w + 0.5
            };
            return Rectangle::new(Point::new(x, l.y), Size::new(1.5, l.h));
        }
        if doc.is_original(p.block) {
            let (x, y) = if p.offset == 0 {
                (l.x - 2.0, l.y)
            } else {
                (l.x + l.w + 0.5, l.y + l.h - m.line)
            };
            return Rectangle::new(Point::new(x, y), Size::new(1.5, m.line));
        }
        let (x, top, h) = self
            .built(doc, p.block)
            .map(|b| caret(&b.para, p.offset))
            .unwrap_or((0.0, 0.0, l.h));
        Rectangle::new(Point::new(l.x + x, l.y + top), Size::new(1.5, h))
    }

    /// Bildlauf so anpassen, dass der Cursor sichtbar ist. `true`, wenn er sich geändert hat.
    fn reveal(&mut self, doc: &Document, m: &Metrics, head: Pos) -> bool {
        let c = self.caret(doc, m, head);
        // Am Anfang und am Ende ganz an den Rand, sonst mit etwas Abstand.
        let top = if c.y < 1.0 {
            0.0
        } else {
            self.pad.0 + c.y - MARGIN
        };
        let bottom = if c.y + c.height > self.height - 1.0 {
            self.pad.0 + self.height + self.pad.1
        } else {
            self.pad.0 + c.y + c.height + MARGIN
        };
        let before = self.offset;
        if bottom > self.offset + self.viewport {
            self.offset = bottom - self.viewport;
        }
        if top < self.offset {
            self.offset = top;
        }
        self.clamp();
        (self.offset - before).abs() > 0.5
    }

    /// Lage der Bildlaufleiste und ihres Griffs (im Widget), falls es etwas zu scrollen gibt.
    fn scrollbar(&self, bounds: Rectangle) -> Option<(Rectangle, f32, f32)> {
        let track = Rectangle::new(
            Point::new(bounds.width - scroll_grip::WIDTH, 0.0),
            Size::new(scroll_grip::WIDTH, bounds.height),
        );
        let metrics = self.grip_metrics();
        scroll_grip::grip_span(track.y, track.height, metrics).map(|(top, h)| (track, top, h))
    }

    fn grip_metrics(&self) -> scroll_grip::Metrics {
        scroll_grip::Metrics {
            viewport: self.viewport,
            content: self.pad.0 + self.height + self.pad.1,
            offset: self.offset,
        }
    }
}

/// Zeile (Lauf) im Absatz: oben, Höhe, erster und letzter Byte-Versatz.
struct Line {
    top: f32,
    height: f32,
    start: usize,
    end: usize,
}

fn lines(para: &Para) -> Vec<Line> {
    let mut out: Vec<Line> = para
        .buffer()
        .layout_runs()
        .map(|run| {
            let start = run.glyphs.iter().map(|g| g.start).min().unwrap_or(0);
            let end = run.glyphs.iter().map(|g| g.end).max().unwrap_or(start);
            Line {
                top: run.line_top,
                height: run.line_height,
                start,
                end,
            }
        })
        .collect();
    if out.is_empty() {
        out.push(Line {
            top: 0.0,
            height: para.min_bounds().height,
            start: 0,
            end: 0,
        });
    }
    out
}

/// Zeile, in der der Cursor bei `offset` steht (am weichen Umbruch: Anfang der nächsten).
fn line_of(lines: &[Line], offset: usize) -> usize {
    lines
        .iter()
        .position(|l| l.start <= offset && offset < l.end)
        .or_else(|| lines.iter().rposition(|l| l.end == offset))
        .unwrap_or(lines.len().saturating_sub(1))
}

/// Cursorpunkt (x, oben, Höhe) im Absatz.
fn caret(para: &Para, offset: usize) -> (f32, f32, f32) {
    let ls = lines(para);
    let i = line_of(&ls, offset);
    let x = para
        .buffer()
        .layout_runs()
        .nth(i)
        .and_then(|run| {
            run.glyphs
                .iter()
                .find(|g| g.start <= offset && offset < g.end)
                .map(|g| g.x)
                .or_else(|| {
                    run.glyphs
                        .iter()
                        .filter(|g| g.end <= offset)
                        .map(|g| g.x + g.w)
                        .reduce(f32::max)
                })
        })
        .unwrap_or(0.0);
    (x, ls[i].top, ls[i].height)
}

/// Treffer im Absatz → Byte-Versatz.
fn hit(para: &Para, point: Point, len: usize) -> usize {
    match para.buffer().hit(point.x, point.y) {
        Some(c) => c.index.min(len),
        None if point.y < 0.0 => 0,
        None => len,
    }
}

/// Fehlerwörter eines Textblocks (Byte-Bereiche).
fn wrong_words(text: &str, misspelled: &BTreeSet<String>) -> Vec<Range<usize>> {
    if misspelled.is_empty() {
        return Vec::new();
    }
    franko_spell::scan::words(text)
        .into_iter()
        .filter(|r| misspelled.contains(&text[r.clone()]))
        .collect()
}

fn handle_rect(image: Rectangle) -> Rectangle {
    Rectangle::new(
        Point::new(
            image.x + image.width - HANDLE / 2.0 - 2.0,
            image.y + image.height - HANDLE / 2.0 - 2.0,
        ),
        Size::new(HANDLE, HANDLE),
    )
}

/// Leere Fehlerliste als Vorgabe.
static NO_WORDS: BTreeSet<String> = BTreeSet::new();

/// Das Widget.
pub struct RichEditor<'a, M> {
    editor: &'a Editor,
    id: Option<Id>,
    images: Option<&'a HashMap<i64, Handle>>,
    originals: Option<&'a HashMap<u64, OriginalView>>,
    misspelled: &'a BTreeSet<String>,
    colors: Colors,
    size: f32,
    padding: Padding,
    placeholder: &'a str,
    autofocus: bool,
    known_width: Option<f32>,
    on_action: Box<dyn Fn(Action) -> M + 'a>,
}

impl<'a, M> RichEditor<'a, M> {
    pub fn new(editor: &'a Editor, colors: Colors, on_action: impl Fn(Action) -> M + 'a) -> Self {
        Self {
            editor,
            id: None,
            images: None,
            originals: None,
            misspelled: &NO_WORDS,
            colors,
            size: 15.0,
            padding: Padding::ZERO,
            placeholder: "",
            autofocus: false,
            known_width: None,
            on_action: Box::new(on_action),
        }
    }

    pub fn id(mut self, id: impl Into<Id>) -> Self {
        self.id = Some(id.into());
        self
    }

    /// Bilder des Entwurfs nach ihrer Kennung.
    pub fn images(mut self, images: &'a HashMap<i64, Handle>) -> Self {
        self.images = Some(images);
        self
    }

    /// Von Blitz ausgelegte Originale (Schlüssel: [`original_key`]).
    pub fn originals(mut self, originals: &'a HashMap<u64, OriginalView>) -> Self {
        self.originals = Some(originals);
        self
    }

    pub fn misspelled(mut self, words: &'a BTreeSet<String>) -> Self {
        self.misspelled = words;
        self
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn placeholder(mut self, text: &'a str) -> Self {
        self.placeholder = text;
        self
    }

    /// Fokus, wenn das Widget neu entsteht (Fenster geöffnet, Modus gewechselt).
    pub fn autofocus(mut self, on: bool) -> Self {
        self.autofocus = on;
        self
    }

    /// Breite, die die Anwendung zuletzt gemeldet bekam ([`Action::Width`]).
    pub fn known_width(mut self, width: Option<f32>) -> Self {
        self.known_width = width;
        self
    }

    fn input<'b>(&'b self, font: Font) -> Input<'b> {
        Input {
            doc: self.editor.doc(),
            head: self.editor.head(),
            originals: self.originals,
            metrics: Metrics::new(self.size),
            font,
            colors: self.colors,
        }
    }

    fn publish(&self, shell: &mut Shell<'_, M>, action: Action) {
        shell.publish((self.on_action)(action));
    }

    fn image_selected(&self, b: usize) -> bool {
        let (from, to) = self.editor.selection();
        from <= Pos::new(b, 0) && Pos::new(b, 1) <= to
    }

    /// Pfeil hoch/runter: Zeile darüber/darunter an der Ziel-x-Position, über Blockgrenzen.
    fn vertical(&self, st: &State, from: Pos, down: bool, goal: f32) -> Pos {
        let doc = self.editor.doc();
        if let Some(built) = st.built(doc, from.block) {
            let ls = lines(&built.para);
            let i = line_of(&ls, from.offset);
            let target = if down {
                (i + 1 < ls.len()).then_some(i + 1)
            } else {
                i.checked_sub(1)
            };
            if let Some(t) = target {
                let l = st.laid[from.block];
                let y = ls[t].top + ls[t].height / 2.0;
                return Pos::new(
                    from.block,
                    hit(&built.para, Point::new(goal - l.x, y), doc.len(from.block)),
                );
            }
        }
        let b = if down {
            from.block + 1
        } else {
            match from.block.checked_sub(1) {
                Some(b) => b,
                None => return doc.start(),
            }
        };
        if b >= doc.blocks.len() {
            return doc.end();
        }
        let l = st.laid[b];
        if doc.is_atomic(b) {
            return Pos::new(b, usize::from(goal > l.x + l.w / 2.0));
        }
        match st.built(doc, b) {
            Some(built) => {
                let ls = lines(&built.para);
                let line = if down { &ls[0] } else { &ls[ls.len() - 1] };
                let y = line.top + line.height / 2.0;
                Pos::new(b, hit(&built.para, Point::new(goal - l.x, y), doc.len(b)))
            }
            None => Pos::new(b, 0),
        }
    }

    /// Pos1/Ende: Anfang bzw. Ende der sichtbaren Zeile.
    fn line_edge(&self, st: &State, from: Pos, end: bool) -> Pos {
        let doc = self.editor.doc();
        let Some(built) = st.built(doc, from.block) else {
            return Pos::new(from.block, if end { doc.len(from.block) } else { 0 });
        };
        let ls = lines(&built.para);
        let i = line_of(&ls, from.offset);
        let offset = if end {
            // Vor dem Leerzeichen am weichen Umbruch stehen bleiben.
            let e = ls[i].end;
            let text = doc.text(from.block);
            if i + 1 < ls.len() && text[..e].ends_with(' ') {
                e - 1
            } else {
                e
            }
        } else {
            ls[i].start
        };
        Pos::new(from.block, offset)
    }

    /// Tastendruck → Aktionen (leer: nicht für den Editor).
    fn keys(
        &self,
        st: &mut State,
        key: &Key,
        physical: keyboard::key::Physical,
        modifiers: keyboard::Modifiers,
        text: Option<&str>,
    ) -> Vec<Action> {
        let ed = self.editor;
        let doc = ed.doc();
        let m = Metrics::new(self.size);
        let head = ed.head();
        let shift = modifiers.shift();
        let command = modifiers.command();
        let jump = modifiers.jump();
        let mut keep_goal = false;
        let shortcut = if command && !modifiers.alt() {
            key.to_latin(physical).map(|c| c.to_ascii_lowercase())
        } else {
            None
        };
        let actions = match (shortcut, key.as_ref()) {
            (Some('b'), _) => vec![Action::Toggle(Mark::Bold)],
            (Some('i'), _) => vec![Action::Toggle(Mark::Italic)],
            (Some('u'), _) => vec![Action::Toggle(Mark::Underline)],
            (Some('k'), _) => vec![Action::Link],
            (Some('a'), _) => vec![Action::SelectAll],
            (Some('z'), _) if shift => vec![Action::Redo],
            (Some('z'), _) => vec![Action::Undo],
            (Some('y'), _) => vec![Action::Redo],
            (Some('c'), _) => vec![Action::Copy],
            (Some('x'), _) => vec![Action::Cut],
            (Some('v'), _) => vec![Action::Paste],
            (_, Key::Named(Named::Enter)) if command => vec![Action::Send],
            (_, Key::Named(Named::Enter)) => vec![Action::Enter],
            (_, Key::Named(Named::Backspace)) if jump && !ed.has_selection() => {
                vec![Action::Move(ed.word_left(head), true), Action::Backspace]
            }
            (_, Key::Named(Named::Backspace)) => vec![Action::Backspace],
            (_, Key::Named(Named::Delete)) if jump && !ed.has_selection() => {
                vec![Action::Move(ed.word_right(head), true), Action::Delete]
            }
            (_, Key::Named(Named::Delete)) => vec![Action::Delete],
            (_, Key::Named(Named::Tab)) if ed.kind_at().is_some_and(Kind::is_list) => {
                vec![Action::Indent(!shift)]
            }
            (_, Key::Named(Named::ArrowLeft)) if ed.has_selection() && !shift => {
                vec![Action::Move(ed.selection().0, false)]
            }
            (_, Key::Named(Named::ArrowRight)) if ed.has_selection() && !shift => {
                vec![Action::Move(ed.selection().1, false)]
            }
            (_, Key::Named(n @ (Named::ArrowLeft | Named::ArrowRight))) => {
                let right = n == Named::ArrowRight;
                let to = if modifiers.macos_command() {
                    self.line_edge(st, head, right)
                } else if jump {
                    if right {
                        ed.word_right(head)
                    } else {
                        ed.word_left(head)
                    }
                } else if right {
                    ed.right(head)
                } else {
                    ed.left(head)
                };
                vec![Action::Move(to, shift)]
            }
            (_, Key::Named(n @ (Named::ArrowUp | Named::ArrowDown))) => {
                let down = n == Named::ArrowDown;
                let to = if modifiers.macos_command() {
                    if down { doc.end() } else { doc.start() }
                } else {
                    let c = st.caret(doc, &m, head);
                    let goal = *st.goal_x.get_or_insert(c.x);
                    keep_goal = true;
                    self.vertical(st, head, down, goal)
                };
                vec![Action::Move(to, shift)]
            }
            (_, Key::Named(Named::Home)) if command => vec![Action::Move(doc.start(), shift)],
            (_, Key::Named(Named::End)) if command => vec![Action::Move(doc.end(), shift)],
            (_, Key::Named(Named::Home)) => {
                vec![Action::Move(self.line_edge(st, head, false), shift)]
            }
            (_, Key::Named(Named::End)) => {
                vec![Action::Move(self.line_edge(st, head, true), shift)]
            }
            (_, Key::Named(n @ (Named::PageUp | Named::PageDown))) => {
                let down = n == Named::PageDown;
                let c = st.caret(doc, &m, head);
                let goal = *st.goal_x.get_or_insert(c.x);
                keep_goal = true;
                let page = (st.viewport - st.pad.0 - st.pad.1 - 2.0 * m.line).max(m.line);
                let y = c.y + c.height / 2.0 + if down { page } else { -page };
                st.offset += if down { page } else { -page };
                st.clamp();
                let y = y.clamp(0.0, (st.height - 1.0).max(0.0));
                vec![Action::Move(st.pos_at(doc, Point::new(goal, y)), shift)]
            }
            _ => match text {
                Some(t) if !command || modifiers.alt() => {
                    let t: String = t.chars().filter(|c| !c.is_control()).collect();
                    if t.is_empty() {
                        Vec::new()
                    } else {
                        vec![Action::Type(t)]
                    }
                }
                _ => Vec::new(),
            },
        };
        if !keep_goal && !actions.is_empty() {
            st.goal_x = None;
        }
        actions
    }
}

impl<M> Widget<M, Theme, Renderer> for RichEditor<'_, M> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            focus: self.autofocus.then(Focus::now),
            ..State::default()
        })
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let st = tree.state.downcast_mut::<State>();
        let max = limits.max();
        let width = (max.width - self.padding.left - self.padding.right).max(self.size * 4.0);
        let input = self.input(renderer.default_font());
        st.pad = (self.padding.top, self.padding.bottom);
        st.width = width;
        st.viewport = if max.height.is_finite() {
            max.height
        } else {
            f32::INFINITY
        };
        st.lay_out(&input, width, BUDGET);
        if !max.height.is_finite() {
            st.viewport = self.padding.top + st.height + self.padding.bottom;
        }
        // Cursor sichtbar halten, wenn er sich bewegt hat (nicht beim Mausrad).
        let doc = input.doc;
        let head = input.head;
        let key = (
            head,
            doc.blocks.get(head.block).map_or(0, |b| b.id),
            self.editor.preedit().map_or(0, str::len),
        );
        if st.follow != Some(key) {
            st.follow = Some(key);
            if st.reveal(doc, &input.metrics, head) {
                st.lay_out(&input, width, 0);
            }
        }
        st.clamp();
        let height = if max.height.is_finite() {
            max.height
        } else {
            st.viewport
        };
        layout::Node::new(Size::new(max.width, height))
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let st = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let doc = self.editor.doc();
        let c = self.colors;
        let m = Metrics::new(self.size);
        let origin = Point::new(
            bounds.x + self.padding.left,
            bounds.y + self.padding.top - st.offset,
        );
        let top = st.offset - self.padding.top;
        let bottom = top + bounds.height;
        let (from, to) = self.editor.selection();
        let selecting = from != to;
        let font = renderer.default_font();
        renderer.with_layer(bounds, |renderer| {
            let mut counters = [0u32; richtext::MAX_LEVEL as usize + 1];
            for (b, block) in doc.blocks.iter().enumerate() {
                // Nummerierung: je Ebene zählen, andere Blöcke setzen zurück.
                let level = usize::from(block.level()).min(counters.len() - 1);
                match block.kind() {
                    Some(Kind::Number) => {
                        counters[level] += 1;
                        counters[level + 1..].fill(0);
                    }
                    Some(Kind::Bullet) => {
                        counters[level..].fill(0);
                    }
                    _ => counters.fill(0),
                }
                let Some(l) = st.laid.get(b).copied() else {
                    break;
                };
                if l.y + l.h < top || l.y > bottom {
                    continue;
                }
                let rect = Rectangle::new(origin + Vector::new(l.x, l.y), Size::new(l.w, l.h));
                let whole = selecting && from <= Pos::new(b, 0) && Pos::new(b, 1) <= to;
                match &block.content {
                    Content::Image { image, .. } => {
                        match self.images.and_then(|i| i.get(image)) {
                            Some(handle) => renderer.draw_image(
                                adv_image::Image {
                                    handle: handle.clone(),
                                    filter_method: adv_image::FilterMethod::Linear,
                                    rotation: iced::Radians(0.0),
                                    border_radius: Default::default(),
                                    opacity: 1.0,
                                    snap: true,
                                },
                                rect,
                                bounds,
                            ),
                            None => renderer.fill_quad(
                                Quad {
                                    bounds: rect,
                                    ..Quad::default()
                                },
                                Background::Color(c.missing),
                            ),
                        }
                        if whole {
                            // Iced zeichnet je Ebene erst Flächen, dann Bilder, dann Text:
                            // Rahmen und Griff über dem Bild brauchen eine eigene Ebene.
                            renderer.with_layer(bounds, |renderer| {
                                renderer.fill_quad(
                                    Quad {
                                        bounds: rect,
                                        border: Border {
                                            color: c.accent,
                                            width: 2.0,
                                            radius: 0.0.into(),
                                        },
                                        ..Quad::default()
                                    },
                                    Background::Color(Color::TRANSPARENT),
                                );
                                renderer.fill_quad(
                                    Quad {
                                        bounds: handle_rect(rect),
                                        border: Border {
                                            color: c.on_accent,
                                            width: 1.0,
                                            radius: 2.0.into(),
                                        },
                                        ..Quad::default()
                                    },
                                    Background::Color(c.accent),
                                );
                            });
                        }
                    }
                    Content::Original { html, .. } => {
                        self.quote_bar(renderer, origin, &m, rect);
                        if whole {
                            renderer.fill_quad(
                                Quad {
                                    bounds: rect.expand(2.0),
                                    ..Quad::default()
                                },
                                Background::Color(c.selection),
                            );
                        }
                        match self
                            .originals
                            .and_then(|o| o.get(&original_key(html)))
                            .filter(|v| v.height > 0.0)
                        {
                            // Breitere Kacheln abschneiden: in eigener Ebene, den `clip`
                            // von `draw_image` beachtet nicht jeder Renderer.
                            Some(view) => renderer.with_layer(
                                rect.intersection(&bounds).unwrap_or_default(),
                                |renderer| {
                                    for (index, tile) in &view.tiles {
                                        let y = *index as f32 * franko_html::TILE_HEIGHT;
                                        let h = (view.height - y).min(franko_html::TILE_HEIGHT);
                                        if h <= 0.0 {
                                            continue;
                                        }
                                        renderer.draw_image(
                                            adv_image::Image {
                                                handle: tile.clone(),
                                                filter_method: adv_image::FilterMethod::Linear,
                                                rotation: iced::Radians(0.0),
                                                border_radius: Default::default(),
                                                opacity: 1.0,
                                                snap: true,
                                            },
                                            Rectangle::new(
                                                Point::new(rect.x, rect.y + y),
                                                Size::new(view.content_width.max(view.width), h),
                                            ),
                                            rect.intersection(&bounds).unwrap_or_default(),
                                        );
                                    }
                                },
                            ),
                            None => {
                                if let Some(built) = st.cache.built.get(&block.id) {
                                    renderer.fill_paragraph(
                                        &built.para,
                                        rect.position(),
                                        c.secondary,
                                        bounds,
                                    );
                                }
                            }
                        }
                    }
                    Content::Text { kind, level, .. } => {
                        let Some(built) = st.cache.built.get(&block.id) else {
                            continue;
                        };
                        let size = m.text_size(*kind);
                        match kind {
                            Kind::Bullet | Kind::Number => {
                                let mark = match (kind, level) {
                                    (Kind::Number, _) => {
                                        format!("{}.", counters[level_index(*level)])
                                    }
                                    (_, 0) => "•".to_owned(),
                                    _ => "◦".to_owned(),
                                };
                                renderer.fill_text(
                                    text::Text {
                                        content: mark,
                                        bounds: Size::new(m.indent, size * LINE),
                                        size: Pixels(size),
                                        line_height: text::LineHeight::Relative(LINE),
                                        font,
                                        align_x: text::Alignment::Right,
                                        align_y: Vertical::Top,
                                        shaping: text::Shaping::Advanced,
                                        wrapping: text::Wrapping::None,
                                    },
                                    Point::new(rect.x - m.size * 0.45, rect.y),
                                    c.secondary,
                                    bounds,
                                );
                            }
                            Kind::Quote => self.quote_bar(renderer, origin, &m, rect),
                            Kind::Paragraph | Kind::Heading => {}
                        }
                        // Auswahl.
                        if selecting && from.block <= b && b <= to.block {
                            let s = if b == from.block { from.offset } else { 0 };
                            let e = if b == to.block { to.offset } else { doc.len(b) };
                            let (cs, ce) = (
                                cosmic_text::Cursor::new(0, s),
                                cosmic_text::Cursor::new(0, e),
                            );
                            for run in built.para.buffer().layout_runs() {
                                if let Some((x, w)) = run.highlight(cs, ce) {
                                    renderer.fill_quad(
                                        Quad {
                                            bounds: Rectangle::new(
                                                Point::new(rect.x + x, rect.y + run.line_top),
                                                Size::new(w, run.line_height),
                                            ),
                                            ..Quad::default()
                                        },
                                        Background::Color(c.selection),
                                    );
                                }
                            }
                            if b < to.block {
                                // Zeilenende mitmarkieren (auch leere Zeilen).
                                let (x, y, h) = caret(&built.para, doc.len(b));
                                renderer.fill_quad(
                                    Quad {
                                        bounds: Rectangle::new(
                                            Point::new(rect.x + x, rect.y + y),
                                            Size::new(m.size * 0.4, h),
                                        ),
                                        ..Quad::default()
                                    },
                                    Background::Color(c.selection),
                                );
                            }
                        }
                        renderer.fill_paragraph(&built.para, rect.position(), c.text, bounds);
                        self.decorations(renderer, block, built, rect, &m);
                    }
                }
            }
            // Platzhalter im leeren Editor.
            if doc.blocks.len() == 1
                && doc.len(0) == 0
                && self.editor.preedit().is_none()
                && !self.placeholder.is_empty()
            {
                renderer.fill_text(
                    text::Text {
                        content: self.placeholder.to_owned(),
                        bounds: Size::new(st.width, m.line),
                        size: Pixels(m.size),
                        line_height: text::LineHeight::Relative(LINE),
                        font,
                        align_x: text::Alignment::Left,
                        align_y: Vertical::Top,
                        shaping: text::Shaping::Advanced,
                        wrapping: text::Wrapping::None,
                    },
                    origin,
                    c.placeholder,
                    bounds,
                );
            }
            // Cursor.
            if let Some(focus) = &st.focus
                && focus.cursor_visible()
                && !selecting
            {
                let r = st.caret(doc, &m, self.editor.head());
                renderer.fill_quad(
                    Quad {
                        bounds: Rectangle::new(origin + Vector::new(r.x, r.y), r.size()),
                        ..Quad::default()
                    },
                    Background::Color(c.accent),
                );
            }
        });
        // Bildlaufleiste wie überall in Franko (scroll_grip).
        if let Some((track, grip_top, grip_h)) = st.scrollbar(bounds) {
            let over = cursor
                .position_in(bounds)
                .is_some_and(|p| track.contains(p));
            let active = over || matches!(st.drag, Drag::Scroll(_));
            let width = if active { 8.0 } else { 6.0 };
            renderer.with_layer(bounds, |renderer| {
                renderer.fill_quad(
                    Quad {
                        bounds: Rectangle::new(
                            Point::new(
                                bounds.x + track.x + (scroll_grip::WIDTH - width) / 2.0,
                                bounds.y + grip_top + 2.0,
                            ),
                            Size::new(width, (grip_h - 4.0).max(width)),
                        ),
                        border: Border {
                            radius: (width / 2.0).into(),
                            ..Border::default()
                        },
                        ..Quad::default()
                    },
                    Background::Color(if active { c.grip.active } else { c.grip.grip }),
                );
            });
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let st = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let doc = self.editor.doc();
        let m = Metrics::new(self.size);
        let left = self.padding.left;
        match event {
            Event::Window(window::Event::Unfocused) => {
                if let Some(focus) = &mut st.focus {
                    focus.window = false;
                }
            }
            Event::Window(window::Event::Focused) => {
                if let Some(focus) = &mut st.focus {
                    focus.window = true;
                    focus.updated_at = Instant::now();
                    shell.request_redraw();
                }
            }
            Event::Window(window::Event::RedrawRequested(now)) => {
                if !st.complete {
                    shell.invalidate_layout();
                    shell.request_redraw();
                }
                let has_originals = doc
                    .blocks
                    .iter()
                    .any(|b| matches!(b.content, Content::Original { .. }));
                let width = st.width - m.quote;
                if has_originals && self.known_width.is_none_or(|w| (w - width).abs() > 0.5) {
                    self.publish(shell, Action::Width(width));
                }
                if let Some(focus) = &mut st.focus
                    && focus.window
                {
                    focus.now = *now;
                    let elapsed = (focus.now - focus.updated_at).as_millis();
                    let wait = BLINK.as_millis() - elapsed % BLINK.as_millis();
                    shell.request_redraw_at(focus.now + Duration::from_millis(wait as u64));
                    let c = st.caret(doc, &m, self.editor.head());
                    let at = Rectangle::new(
                        bounds.position()
                            + Vector::new(left + c.x, self.padding.top - st.offset + c.y),
                        c.size(),
                    );
                    shell.request_input_method(&InputMethod::Enabled {
                        cursor: at,
                        purpose: Purpose::Normal,
                        preedit: self.editor.preedit().map(|p| Preedit {
                            content: p,
                            selection: None,
                            text_size: Some(Pixels(m.size)),
                        }),
                    });
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                if !cursor.is_over(bounds) {
                    return;
                }
                let dy = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => y * WHEEL_LINE,
                    mouse::ScrollDelta::Pixels { y, .. } => *y,
                };
                let before = st.offset;
                st.offset -= dy;
                st.clamp();
                if (st.offset - before).abs() > f32::EPSILON {
                    shell.capture_event();
                    if !st.complete {
                        shell.invalidate_layout();
                    }
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(p) = cursor.position_in(bounds) else {
                    st.focus = None;
                    return;
                };
                let window_focus = st.focus.as_ref().is_none_or(|f| f.window);
                st.focus = Some(Focus {
                    window: window_focus,
                    ..Focus::now()
                });
                shell.capture_event();
                shell.request_redraw();
                if let Some((track, grip_top, grip_h)) = st.scrollbar(bounds)
                    && track.contains(p)
                {
                    if p.y >= grip_top && p.y <= grip_top + grip_h {
                        st.drag = Drag::Scroll(p.y - grip_top);
                    } else {
                        let page = st.viewport * 0.9;
                        st.offset += if p.y < grip_top { -page } else { page };
                        st.clamp();
                        if !st.complete {
                            shell.invalidate_layout();
                        }
                    }
                    return;
                }
                let q = st.to_content(p, left);
                let pos = st.pos_at(doc, q);
                st.goal_x = None;
                if doc.is_atomic(pos.block) {
                    let l = st.laid[pos.block];
                    if doc.is_image(pos.block)
                        && self.image_selected(pos.block)
                        && handle_rect(l.rect()).contains(q)
                    {
                        st.drag = Drag::Resize {
                            block: pos.block,
                            start_w: l.w,
                            start_x: q.x,
                            first: true,
                        };
                        return;
                    }
                    if st.modifiers.shift() {
                        self.publish(shell, Action::Move(pos, true));
                    } else {
                        self.publish(
                            shell,
                            Action::Select(Pos::new(pos.block, 0), Pos::new(pos.block, 1)),
                        );
                    }
                    st.drag = Drag::None;
                    return;
                }
                let click = Click::new(p, mouse::Button::Left, st.last_click);
                st.last_click = Some(click);
                match click.kind() {
                    click::Kind::Single => {
                        st.drag = Drag::Select;
                        self.publish(shell, Action::Move(pos, st.modifiers.shift()));
                    }
                    click::Kind::Double => {
                        st.drag = Drag::None;
                        self.publish(shell, Action::SelectWord(pos));
                    }
                    click::Kind::Triple => {
                        st.drag = Drag::None;
                        self.publish(shell, Action::SelectBlock(pos));
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                let Some(p) = cursor.position_in(bounds) else {
                    return;
                };
                if st.focus.is_none() {
                    st.focus = Some(Focus::now());
                }
                let pos = st.pos_at(doc, st.to_content(p, left));
                shell.capture_event();
                self.publish(shell, Action::Context(pos, p));
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let Some(abs) = cursor.position() else {
                    return;
                };
                let p = abs - Vector::new(bounds.x, bounds.y);
                match st.drag {
                    Drag::Select => {
                        // Am Rand weiterrollen.
                        if p.y < 0.0 {
                            st.offset += p.y.max(-m.line);
                        } else if p.y > bounds.height {
                            st.offset += (p.y - bounds.height).min(m.line);
                        }
                        st.clamp();
                        let clamped = Point::new(p.x, p.y.clamp(0.0, bounds.height));
                        let pos = st.pos_at(doc, st.to_content(clamped, left));
                        self.publish(shell, Action::Move(pos, true));
                        shell.request_redraw();
                    }
                    Drag::Resize {
                        block,
                        start_w,
                        start_x,
                        first,
                    } => {
                        let q = st.to_content(p, left);
                        let w = (start_w + q.x - start_x)
                            .clamp(richtext::MIN_IMAGE_WIDTH as f32, st.width.max(1.0));
                        self.publish(shell, Action::Resize(block, w.round() as u32, first));
                        st.drag = Drag::Resize {
                            block,
                            start_w,
                            start_x,
                            first: false,
                        };
                    }
                    Drag::Scroll(grab) => {
                        if let Some((track, _, grip_h)) = st.scrollbar(bounds) {
                            st.offset = scroll_grip::offset_for(
                                p.y - grab,
                                track.y,
                                track.height,
                                grip_h,
                                st.grip_metrics(),
                            );
                            st.clamp();
                            if !st.complete {
                                shell.invalidate_layout();
                            }
                            shell.request_redraw();
                        }
                    }
                    Drag::None => {
                        if cursor.is_over(bounds) {
                            // Griff der Leiste hervorheben.
                            shell.request_redraw();
                        }
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if !matches!(st.drag, Drag::None) {
                    st.drag = Drag::None;
                    shell.request_redraw();
                }
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                st.modifiers = *modifiers;
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                physical_key,
                modifiers,
                text,
                ..
            }) => {
                if st.focus.is_none() {
                    return;
                }
                st.modifiers = *modifiers;
                if crate::app::is_menu_key(key, *modifiers) {
                    // Kontextmenü am Cursor, soweit er zu sehen ist.
                    let c = st.caret(doc, &m, self.editor.head());
                    let y = self.padding.top - st.offset + c.y + c.height / 2.0;
                    let at = Point::new(left + c.x, y.clamp(0.0, bounds.height));
                    shell.capture_event();
                    self.publish(shell, Action::Context(self.editor.head(), at));
                    return;
                }
                let actions = self.keys(st, key, *physical_key, *modifiers, text.as_deref());
                if actions.is_empty() {
                    return;
                }
                if let Some(focus) = &mut st.focus {
                    focus.updated_at = Instant::now();
                    focus.now = focus.updated_at;
                }
                for a in actions {
                    self.publish(shell, a);
                }
                shell.capture_event();
                shell.request_redraw();
            }
            Event::InputMethod(ime) => {
                if st.focus.is_none() {
                    return;
                }
                match ime {
                    input_method::Event::Preedit(t, _) => {
                        let t = (!t.is_empty()).then(|| t.clone());
                        self.publish(shell, Action::Preedit(t));
                    }
                    input_method::Event::Commit(t) => {
                        self.publish(shell, Action::Preedit(None));
                        self.publish(shell, Action::Type(t.clone()));
                    }
                    input_method::Event::Opened | input_method::Event::Closed => return,
                }
                shell.capture_event();
                shell.request_redraw();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let st = tree.state.downcast_ref::<State>();
        match st.drag {
            Drag::Resize { .. } => return mouse::Interaction::ResizingDiagonallyDown,
            Drag::Scroll(_) => return mouse::Interaction::Idle,
            Drag::Select | Drag::None => {}
        }
        let bounds = layout.bounds();
        let Some(p) = cursor.position_in(bounds) else {
            return mouse::Interaction::None;
        };
        if st
            .scrollbar(bounds)
            .is_some_and(|(track, _, _)| track.contains(p))
        {
            return mouse::Interaction::Idle;
        }
        let doc = self.editor.doc();
        let q = st.to_content(p, self.padding.left);
        let pos = st.pos_at(doc, q);
        if doc.is_atomic(pos.block) {
            let l = st.laid[pos.block];
            if doc.is_image(pos.block)
                && self.image_selected(pos.block)
                && handle_rect(l.rect()).contains(q)
            {
                return mouse::Interaction::ResizingDiagonallyDown;
            }
            return mouse::Interaction::Pointer;
        }
        mouse::Interaction::Text
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let st = tree.state.downcast_mut::<State>();
        operation.focusable(self.id.as_ref(), layout.bounds(), st);
    }
}

fn level_index(level: u8) -> usize {
    usize::from(level).min(richtext::MAX_LEVEL as usize)
}

impl<M> RichEditor<'_, M> {
    fn quote_bar(&self, renderer: &mut Renderer, origin: Point, m: &Metrics, rect: Rectangle) {
        renderer.fill_quad(
            Quad {
                bounds: Rectangle::new(
                    Point::new(origin.x + m.bar, rect.y),
                    Size::new(3.0, rect.height),
                ),
                ..Quad::default()
            },
            Background::Color(self.colors.quote),
        );
    }

    /// Unter-/Durchstreichen und Rechtschreib-Wellen aus den Glyphen.
    fn decorations(
        &self,
        renderer: &mut Renderer,
        block: &richtext::Block,
        built: &Built,
        rect: Rectangle,
        m: &Metrics,
    ) {
        let c = self.colors;
        let wrong = if block.role == Role::Own {
            wrong_words(&block.plain(), self.misspelled)
        } else {
            Vec::new()
        };
        let any_decor = built.decor.iter().any(|d| d.under || d.strike);
        if !any_decor && wrong.is_empty() {
            return;
        }
        let thick = (m.size / 15.0).max(1.0);
        for run in built.para.buffer().layout_runs() {
            let base = rect.y + run.line_y;
            for g in run.glyphs {
                let d = built.decor.get(g.metadata).copied().unwrap_or_default();
                let mut line = |y: f32, color: Color| {
                    renderer.fill_quad(
                        Quad {
                            bounds: Rectangle::new(
                                Point::new(rect.x + g.x, y),
                                Size::new(g.w, thick),
                            ),
                            ..Quad::default()
                        },
                        Background::Color(color),
                    );
                };
                if d.under {
                    line(base + m.size * 0.12, if d.link { c.link } else { c.text });
                }
                if d.strike {
                    line(base - g.font_size * 0.3, c.text);
                }
                if wrong.iter().any(|r| r.contains(&g.start)) {
                    // Welle aus 2-px-Stücken, abwechselnd oben/unten.
                    let mut x = (g.x / 2.0).floor() * 2.0;
                    while x < g.x + g.w {
                        let up = ((x / 2.0) as i32) % 2 == 0;
                        renderer.fill_quad(
                            Quad {
                                bounds: Rectangle::new(
                                    Point::new(
                                        rect.x + x,
                                        base + m.size * 0.15 + if up { 0.0 } else { 1.2 },
                                    ),
                                    Size::new(2.0, 1.2),
                                ),
                                ..Quad::default()
                            },
                            Background::Color(c.spell),
                        );
                        x += 2.0;
                    }
                }
            }
        }
    }
}

impl<'a, M: 'a> From<RichEditor<'a, M>> for Element<'a, M, Theme, Renderer> {
    fn from(e: RichEditor<'a, M>) -> Self {
        Element::new(e)
    }
}

#[cfg(test)]
mod tests;
