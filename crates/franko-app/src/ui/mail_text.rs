//! Markierbarer Text der Mail-Ansicht (B11): Blöcke mit Zitatbalken, Links und Suchtreffern.
//!
//! Ziehen markiert, auch über Blöcke hinweg; Doppelklick wählt ein Wort, Dreifachklick einen
//! Absatz, Umschalt+Klick erweitert. Strg+C (macOS: Cmd+C) meldet den markierten Text zum
//! Kopieren, Strg+A wählt nach einem Klick hinein den ganzen Text, ein Rechtsklick auf eine
//! Auswahl meldet das Kontextmenü. Ein Klick außerhalb hebt die Auswahl auf. Die Auswahl lebt
//! im Widget; ändert sich der Inhalt, ist sie weg.
//!
//! Links: Klick ohne Ziehen → `on_link(ziel)`, Zeiger auf einem Link → `on_hover(Some(ziel))`
//! (Statuszeile), Zeiger weg → `on_hover(None)`.

use std::borrow::Cow;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

use franko_core::selection::{Pos, Selection, floor_char, paragraph_at, word_at};
use iced::advanced::layout::{self, Layout};
use iced::advanced::mouse;
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::{self, Paragraph as _, Renderer as _};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell};
use iced::alignment::Vertical;
use iced::widget::text::{Alignment, LineHeight, Shaping, Wrapping};
use iced::{
    Color, Element, Event, Font, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector,
    keyboard,
};

type Paragraph = <Renderer as text::Renderer>::Paragraph;
pub type Span<'a> = text::Span<'a, String, Font>;

/// Zitatbalken links neben einem Block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub x: f32,
    pub width: f32,
    pub color: Color,
}

/// Ein Block: eigener Absatz mit Farbe, Rändern und optionalem Balken.
struct Piece<'a> {
    spans: Vec<Span<'a>>,
    plain: String,
    color: Color,
    left: f32,
    right: f32,
    bar: Option<Bar>,
}

impl Piece<'_> {
    fn hash(&self, size: f32, font: Font, wrapping: Wrapping) -> u64 {
        let mut h = DefaultHasher::new();
        size.to_bits().hash(&mut h);
        font.hash(&mut h);
        std::mem::discriminant(&wrapping).hash(&mut h);
        for span in &self.spans {
            span.text.hash(&mut h);
            span.link.hash(&mut h);
            span.font.hash(&mut h);
            span.size.map(|s| s.0.to_bits()).hash(&mut h);
            span.color.map(color_bits).hash(&mut h);
        }
        h.finish()
    }
}

fn color_bits(c: Color) -> [u32; 4] {
    [c.r.to_bits(), c.g.to_bits(), c.b.to_bits(), c.a.to_bits()]
}

type Callback<'a, T, Message> = Box<dyn Fn(T) -> Message + 'a>;

pub struct MailText<'a, Message> {
    pieces: Vec<Piece<'a>>,
    size: f32,
    font: Font,
    color: Color,
    link_color: Color,
    selection: Color,
    spacing: f32,
    wrapping: Wrapping,
    on_copy: Callback<'a, String, Message>,
    on_select: Option<Callback<'a, String, Message>>,
    on_menu: Option<Box<dyn Fn(Point, String) -> Message + 'a>>,
    on_link: Option<Callback<'a, String, Message>>,
    on_hover: Option<Callback<'a, Option<String>, Message>>,
}

impl<'a, Message> MailText<'a, Message> {
    /// Leerer Text; `selection` ist die Farbe der Markierung, `on_copy` bekommt den Text für
    /// die Zwischenablage (Strg+C).
    pub fn new(
        size: f32,
        font: Font,
        color: Color,
        selection: Color,
        on_copy: impl Fn(String) -> Message + 'a,
    ) -> Self {
        Self {
            pieces: Vec::new(),
            size,
            font,
            color,
            link_color: color,
            selection,
            spacing: 0.0,
            wrapping: Wrapping::WordOrGlyph,
            on_copy: Box::new(on_copy),
            on_select: None,
            on_menu: None,
            on_link: None,
            on_hover: None,
        }
    }

    /// Ein Block aus schlichtem Text.
    pub fn text(self, content: impl Into<Cow<'a, str>>) -> Self {
        let span = Span::new(content.into());
        self.spans(vec![span])
    }

    /// Ein Block aus Stücken mit eigener Schrift, Größe oder Farbe.
    pub fn spans(mut self, spans: Vec<Span<'a>>) -> Self {
        let plain = spans.iter().map(|s| s.text.as_ref()).collect();
        self.pieces.push(Piece {
            spans,
            plain,
            color: self.color,
            left: 0.0,
            right: 0.0,
            bar: None,
        });
        self
    }

    /// Ein Block aus Text und Linkzielen; Links in `link_color`, unterstrichen.
    pub fn linked(self, pieces: &'a [(String, Option<String>)]) -> Self {
        let (font, link_color) = (self.font, self.link_color);
        let spans = pieces
            .iter()
            .map(|(text, link)| {
                let span = Span::new(text.as_str()).font(font);
                match link {
                    Some(target) => span.link(target.clone()).color(link_color).underline(true),
                    None => span,
                }
            })
            .collect();
        self.spans(spans)
    }

    /// Farbe, Ränder und Balken des zuletzt angefügten Blocks (Zitate).
    pub fn quote(mut self, color: Color, left: f32, right: f32, bar: Option<Bar>) -> Self {
        if let Some(piece) = self.pieces.last_mut() {
            piece.color = color;
            piece.left = left;
            piece.right = right;
            piece.bar = bar;
        }
        self
    }

    /// Hebt im zuletzt angefügten Block Bereiche hervor (Suchtreffer): Byte-Bereiche in seinem
    /// Text, an Zeichengrenzen.
    pub fn mark(mut self, marks: &[Range<usize>], background: Color) -> Self {
        let Some(piece) = self.pieces.last_mut() else {
            return self;
        };
        if marks.is_empty() {
            return self;
        }
        let mut out = Vec::with_capacity(piece.spans.len() + 2 * marks.len());
        let mut start = 0;
        for span in std::mem::take(&mut piece.spans) {
            let len = span.text.len();
            let end = start + len;
            let mut cuts = vec![0, len];
            for m in marks {
                for at in [m.start, m.end] {
                    if at > start && at < end {
                        cuts.push(at - start);
                    }
                }
            }
            cuts.sort_unstable();
            cuts.dedup();
            for w in cuts.windows(2) {
                let (a, b) = (w[0], w[1]);
                let mut part = span.clone();
                part.text = match &span.text {
                    Cow::Borrowed(t) => Cow::Borrowed(&t[a..b]),
                    Cow::Owned(t) => Cow::Owned(t[a..b].to_owned()),
                };
                if marks
                    .iter()
                    .any(|m| m.start <= start + a && start + b <= m.end)
                {
                    part = part.background(background);
                }
                out.push(part);
            }
            start = end;
        }
        piece.spans = out;
        self
    }

    /// Farbe für Links in später angefügten Blöcken.
    pub fn link_color(mut self, color: Color) -> Self {
        self.link_color = color;
        self
    }

    /// Links anklickbar machen; `on_hover` meldet das Ziel unter dem Zeiger.
    pub fn links(
        mut self,
        on_link: impl Fn(String) -> Message + 'a,
        on_hover: impl Fn(Option<String>) -> Message + 'a,
    ) -> Self {
        self.on_link = Some(Box::new(on_link));
        self.on_hover = Some(Box::new(on_hover));
        self
    }

    /// Meldet eine fertige Auswahl (Maus losgelassen, Strg+A) – unter Linux die Primärauswahl.
    pub fn on_select(mut self, f: impl Fn(String) -> Message + 'a) -> Self {
        self.on_select = Some(Box::new(f));
        self
    }

    /// Rechtsklick auf eine Auswahl: Stelle im Widget und markierter Text.
    pub fn on_menu(mut self, f: impl Fn(Point, String) -> Message + 'a) -> Self {
        self.on_menu = Some(Box::new(f));
        self
    }

    /// Abstand zwischen Blöcken.
    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }

    pub fn wrapping(mut self, wrapping: Wrapping) -> Self {
        self.wrapping = wrapping;
        self
    }

    fn plains(&self) -> Vec<&str> {
        self.pieces.iter().map(|p| p.plain.as_str()).collect()
    }

    fn selected(&self, state: &State) -> String {
        state.selection.text(&self.plains())
    }

    /// Stelle im Text unter einem Punkt (relativ zum Widget). Über dem Text zählt der Anfang,
    /// darunter das Ende, in einer Lücke zwischen Blöcken der nähere.
    fn pos_at(&self, state: &State, point: Point) -> Pos {
        let Some(last) = state.blocks.len().checked_sub(1) else {
            return Pos::default();
        };
        let block = state
            .blocks
            .iter()
            .position(|l| point.y < l.top + l.height + self.spacing / 2.0)
            .unwrap_or(last);
        let (laid, Some(piece)) = (&state.blocks[block], self.pieces.get(block)) else {
            return Pos::default();
        };
        let len = piece.plain.len();
        let local = Point::new(point.x - piece.left, point.y - laid.top);
        let offset = if local.y < 0.0 {
            0
        } else if local.y >= laid.height {
            len
        } else {
            match laid.paragraph.buffer().hit(local.x, local.y) {
                Some(c) => laid.starts.get(c.line).copied().unwrap_or(len) + c.index,
                None => len,
            }
        };
        Pos::new(block, floor_char(&piece.plain, offset))
    }

    /// Link unter einem Punkt (Block, Stück).
    fn link_at(&self, state: &State, point: Point) -> Option<(usize, usize)> {
        state
            .blocks
            .iter()
            .zip(&self.pieces)
            .enumerate()
            .find_map(|(i, (laid, piece))| {
                let local = Point::new(point.x - piece.left, point.y - laid.top);
                if local.y < 0.0 || local.y >= laid.height {
                    return None;
                }
                let span = laid.paragraph.hit_span(local)?;
                piece.spans.get(span)?.link.as_ref().map(|_| (i, span))
            })
    }

    fn link(&self, (block, span): (usize, usize)) -> Option<String> {
        self.pieces.get(block)?.spans.get(span)?.link.clone()
    }

    /// Bereich einer Einheit (Zeichen, Wort, Absatz) an einer Stelle.
    fn unit_at(&self, unit: Unit, pos: Pos) -> (Pos, Pos) {
        let text = self.pieces.get(pos.block).map_or("", |p| p.plain.as_str());
        let range = match unit {
            Unit::Char => pos.offset..pos.offset,
            Unit::Word => word_at(text, pos.offset),
            Unit::Paragraph => paragraph_at(text, pos.offset),
        };
        (
            Pos::new(pos.block, range.start),
            Pos::new(pos.block, range.end),
        )
    }

    fn publish_selection(&self, state: &State, shell: &mut Shell<'_, Message>) {
        if let Some(on_select) = &self.on_select
            && !state.selection.is_empty()
        {
            shell.publish(on_select(self.selected(state)));
        }
    }
}

/// Wonach beim Ziehen erweitert wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Char,
    Word,
    Paragraph,
}

#[derive(Debug, Clone, Copy)]
struct Drag {
    unit: Unit,
    /// Bereich, mit dem das Ziehen begann (Wort beim Doppelklick usw.).
    origin: (Pos, Pos),
}

/// Ein ausgelegter Block.
struct Laid {
    paragraph: Paragraph,
    /// Inhalt und Breite, für die `paragraph` gilt.
    key: (u64, u32),
    top: f32,
    height: f32,
    /// Byte-Anfang jeder Zeile des Absatzes (cosmic-text trennt an Zeilenumbrüchen).
    starts: Vec<usize>,
}

#[derive(Default)]
struct State {
    blocks: Vec<Laid>,
    /// Inhalt aller Blöcke; ändert er sich, ist die Auswahl weg.
    content: u64,
    selection: Selection,
    drag: Option<Drag>,
    /// Zuletzt hier hineingeklickt (Strg+A wirkt dann hier).
    focused: bool,
    last_click: Option<mouse::Click>,
    modifiers: keyboard::Modifiers,
    hovered: Option<(usize, usize)>,
    pressed: Option<(usize, usize)>,
}

impl State {
    fn blur(&mut self, shell: &mut Shell<'_, impl Sized>) {
        self.focused = false;
        self.drag = None;
        if !self.selection.is_empty() {
            self.selection = Selection::default();
            shell.request_redraw();
        }
    }
}

/// Byte-Anfänge der Zeilen eines Absatzes.
fn line_starts(paragraph: &Paragraph) -> Vec<usize> {
    let mut at = 0;
    paragraph
        .buffer()
        .lines
        .iter()
        .map(|line| {
            let start = at;
            at += line.text().len() + line.ending().as_str().len();
            start
        })
        .collect()
}

/// Flächen der Markierung in einem Block (relativ zum Block). Ein markierter Zeilenumbruch
/// erscheint als schmale Fläche hinter dem Zeilenende.
fn selection_rects(
    laid: &Laid,
    range: &Range<usize>,
    break_after: bool,
    size: f32,
) -> Vec<Rectangle> {
    let buffer = laid.paragraph.buffer();
    let runs: Vec<_> = buffer.layout_runs().collect();
    let newline = size * 0.35;
    let mut out = Vec::new();
    for (i, run) in runs.iter().enumerate() {
        let base = laid.starts.get(run.line_i).copied().unwrap_or(0);
        let mut x0 = f32::MAX;
        let mut x1 = f32::MIN;
        for g in run.glyphs {
            if base + g.start < range.end && base + g.end > range.start {
                x0 = x0.min(g.x);
                x1 = x1.max(g.x + g.w);
            }
        }
        // Zeilenende: Umbruch innerhalb der Auswahl (bzw. Übergang in den nächsten Block).
        let ends_line = runs.get(i + 1).is_none_or(|next| next.line_i != run.line_i);
        if ends_line {
            let len = buffer.lines.get(run.line_i).map_or(0, |l| l.text().len());
            let end = base + len;
            let last = run.line_i + 1 == buffer.lines.len();
            let selected = if last {
                break_after
            } else {
                range.start <= end && end < range.end
            };
            if selected {
                let from = if x1 > f32::MIN { x1 } else { run.line_w };
                x0 = x0.min(from);
                x1 = from + newline;
            }
        }
        if x1 > x0 {
            out.push(Rectangle::new(
                Point::new(x0, run.line_top),
                Size::new(x1 - x0, run.line_height),
            ));
        }
    }
    out
}

impl<Message> Widget<Message, Theme, Renderer> for MailText<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let origin = layout.bounds().position();
        for (laid, piece) in state.blocks.iter().zip(&self.pieces) {
            let bounds = Rectangle::new(
                Point::new(origin.x + piece.left, origin.y + laid.top),
                Size::new(layout.bounds().width - piece.left, laid.height),
            );
            operation.text(None, bounds, &piece.plain);
        }
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<State>();
        let width = limits.max().width;
        let hashes: Vec<u64> = self
            .pieces
            .iter()
            .map(|p| p.hash(self.size, self.font, self.wrapping))
            .collect();
        let mut all = DefaultHasher::new();
        hashes.hash(&mut all);
        let content = all.finish();
        if state.content != content {
            state.content = content;
            state.selection = Selection::default();
            state.drag = None;
            state.hovered = None;
            state.pressed = None;
        }
        state.blocks.truncate(self.pieces.len());
        let mut y = 0.0;
        let mut widest: f32 = 0.0;
        for (i, (piece, hash)) in self.pieces.iter().zip(hashes).enumerate() {
            let text_width = (width - piece.left - piece.right).max(1.0);
            let key = (hash, text_width.to_bits());
            if state.blocks.get(i).is_none_or(|l| l.key != key) {
                let paragraph = Paragraph::with_spans(text::Text {
                    content: piece.spans.as_slice(),
                    bounds: Size::new(text_width, f32::INFINITY),
                    size: Pixels(self.size),
                    line_height: LineHeight::default(),
                    font: self.font,
                    align_x: Alignment::Default,
                    align_y: Vertical::Top,
                    shaping: Shaping::Advanced,
                    wrapping: self.wrapping,
                });
                let laid = Laid {
                    starts: line_starts(&paragraph),
                    paragraph,
                    key,
                    top: 0.0,
                    height: 0.0,
                };
                if i < state.blocks.len() {
                    state.blocks[i] = laid;
                } else {
                    state.blocks.push(laid);
                }
            }
            let laid = &mut state.blocks[i];
            let size = laid.paragraph.min_bounds();
            if i > 0 {
                y += self.spacing;
            }
            laid.top = y;
            laid.height = size.height;
            y += size.height;
            widest = widest.max(piece.left + size.width + piece.right);
        }
        let size = limits.resolve(Length::Fill, Length::Shrink, Size::new(widest, y));
        layout::Node::new(size)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if !bounds.intersects(viewport) {
            return;
        }
        let state = tree.state.downcast_ref::<State>();
        let line_height = LineHeight::default().to_absolute(Pixels(self.size)).0;
        let baseline = self.size + (line_height - self.size) / 2.0;
        for (i, (laid, piece)) in state.blocks.iter().zip(&self.pieces).enumerate() {
            let top = bounds.y + laid.top;
            let area = Rectangle::new(
                Point::new(bounds.x, top),
                Size::new(bounds.width, laid.height),
            );
            if !area.intersects(viewport) {
                continue;
            }
            if let Some(bar) = piece.bar {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle::new(
                            Point::new(bounds.x + bar.x, top),
                            Size::new(bar.width, laid.height),
                        ),
                        ..renderer::Quad::default()
                    },
                    bar.color,
                );
            }
            let origin = Point::new(bounds.x + piece.left, top);
            let shift = origin - Point::ORIGIN;
            // Suchtreffer hinter dem Text.
            for (index, span) in piece.spans.iter().enumerate() {
                let Some(highlight) = span.highlight else {
                    continue;
                };
                for region in laid.paragraph.span_bounds(index) {
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds: region + shift,
                            border: highlight.border,
                            ..renderer::Quad::default()
                        },
                        highlight.background,
                    );
                }
            }
            // Markierung.
            if let Some(range) = state.selection.in_block(i, piece.plain.len()) {
                let rects =
                    selection_rects(laid, &range, state.selection.crosses_end_of(i), self.size);
                for rect in rects {
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds: rect + shift,
                            ..renderer::Quad::default()
                        },
                        self.selection,
                    );
                }
            }
            // Links unterstrichen, unter dem Zeiger etwas kräftiger.
            for (index, span) in piece.spans.iter().enumerate() {
                if span.link.is_none() {
                    continue;
                }
                let color = span.color.unwrap_or(piece.color);
                let thickness = if state.hovered == Some((i, index)) {
                    2.0
                } else {
                    1.0
                };
                for region in laid.paragraph.span_bounds(index) {
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds: Rectangle::new(
                                region.position()
                                    + shift
                                    + Vector::new(0.0, baseline - self.size * 0.08),
                                Size::new(region.width, thickness),
                            ),
                            ..renderer::Quad::default()
                        },
                        color,
                    );
                }
            }
            renderer.fill_paragraph(&laid.paragraph, origin, piece.color, *viewport);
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
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let inside = cursor.position_in(bounds);
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => state.modifiers = *m,
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                if let (Some(drag), Some(at)) = (state.drag, cursor.position()) {
                    let pos = self.pos_at(state, at - (bounds.position() - Point::ORIGIN));
                    let (start, end) = self.unit_at(drag.unit, pos);
                    let selection = if start < drag.origin.0 {
                        Selection::new(drag.origin.1, start)
                    } else {
                        Selection::new(drag.origin.0, end)
                    };
                    if selection != state.selection {
                        state.selection = selection;
                        shell.request_redraw();
                    }
                }
                if let Some(on_hover) = &self.on_hover {
                    let hovered = inside
                        .filter(|_| state.drag.is_none())
                        .and_then(|p| self.link_at(state, p));
                    if hovered != state.hovered {
                        state.hovered = hovered;
                        shell.publish(on_hover(hovered.and_then(|h| self.link(h))));
                        shell.request_redraw();
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let (Some(point), Some(at)) = (inside, cursor.position()) else {
                    state.blur(shell);
                    return;
                };
                let click = mouse::Click::new(at, mouse::Button::Left, state.last_click);
                state.last_click = Some(click);
                state.focused = true;
                let pos = self.pos_at(state, point);
                let unit = match click.kind() {
                    mouse::click::Kind::Single => Unit::Char,
                    mouse::click::Kind::Double => Unit::Word,
                    mouse::click::Kind::Triple => Unit::Paragraph,
                };
                state.pressed = (unit == Unit::Char && !state.modifiers.shift())
                    .then(|| self.link_at(state, point))
                    .flatten();
                if unit == Unit::Char && state.modifiers.shift() {
                    // Umschalt+Klick: vom bisherigen Anfang bis hierher.
                    let anchor = state.selection.anchor;
                    state.selection.focus = pos;
                    state.drag = Some(Drag {
                        unit,
                        origin: (anchor, anchor),
                    });
                } else {
                    let (start, end) = self.unit_at(unit, pos);
                    state.selection = Selection::new(start, end);
                    state.drag = Some(Drag {
                        unit,
                        origin: (start, end),
                    });
                }
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => match inside {
                Some(point) if !state.selection.is_empty() => {
                    if let Some(on_menu) = &self.on_menu {
                        shell.publish(on_menu(point, self.selected(state)));
                        shell.capture_event();
                    }
                }
                Some(_) => {}
                None => state.blur(shell),
            },
            Event::Mouse(mouse::Event::ButtonPressed(_)) if inside.is_none() => state.blur(shell),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.drag.take().is_none() {
                    return;
                }
                let pressed = state.pressed.take();
                if state.selection.is_empty() {
                    let hovered = inside.and_then(|p| self.link_at(state, p));
                    if let (Some(on_link), Some(link)) = (&self.on_link, pressed)
                        && hovered == Some(link)
                        && let Some(target) = self.link(link)
                    {
                        shell.publish(on_link(target));
                    }
                } else {
                    self.publish_selection(state, shell);
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                physical_key,
                modifiers,
                ..
            }) if state.focused && modifiers.command() => match key.to_latin(*physical_key) {
                Some('c') if !state.selection.is_empty() => {
                    shell.publish((self.on_copy)(self.selected(state)));
                    shell.capture_event();
                }
                Some('a') => {
                    state.selection = Selection::all(&self.plains());
                    self.publish_selection(state, shell);
                    shell.capture_event();
                    shell.request_redraw();
                }
                _ => {}
            },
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
        let state = tree.state.downcast_ref::<State>();
        if state.drag.is_some() {
            mouse::Interaction::Text
        } else if state.hovered.is_some() {
            mouse::Interaction::Pointer
        } else if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::None
        }
    }
}

impl<'a, Message: 'a> From<MailText<'a, Message>> for Element<'a, Message> {
    fn from(widget: MailText<'a, Message>) -> Self {
        Element::new(widget)
    }
}
