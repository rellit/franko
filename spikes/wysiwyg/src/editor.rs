//! Das Editor-Widget: zeichnet ein [`Doc`] mit Iced-`Paragraph`s (cosmic-text) je Block und
//! übersetzt Maus, Tastatur und IME in [`Action`]s mit fertig aufgelösten Positionen. Das Modell
//! bleibt rein; Auslegen, Treffer und Cursorbewegung liegen hier.

use std::collections::HashMap;

use iced::advanced::graphics::text::cosmic_text;
use iced::advanced::image::{self as adv_image, Renderer as _};
use iced::advanced::input_method::{self, InputMethod, Preedit, Purpose};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad, Renderer as _};
use iced::advanced::text::{self, Paragraph as _, Renderer as _, Span};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell};
use iced::alignment::Vertical;
use iced::font::{Style as FontStyle, Weight};
use iced::keyboard::{self, Key, key::Named};
use iced::{
    Background, Border, Color, Element, Event, Font, Length, Pixels, Point, Rectangle, Renderer,
    Size, Theme, mouse, window,
};

use crate::doc::{self, Content, Doc, Flag, Kind, Pos};

pub type Para = <Renderer as text::Renderer>::Paragraph;

pub const BODY: f32 = 15.0;
pub const HEADING: f32 = 22.0;
pub const GAP: f32 = 8.0;
pub const INDENT: f32 = 26.0;
const HANDLE: f32 = 10.0;
const ACCENT: Color = Color::from_rgb(0.05, 0.45, 0.47);
const SELECTION: Color = Color::from_rgba(0.05, 0.45, 0.47, 0.25);
const LINK: Color = Color::from_rgb(0.1, 0.35, 0.8);
const SPELL: Color = Color::from_rgb(0.85, 0.2, 0.15);

#[derive(Debug, Clone)]
pub enum Action {
    Move(Pos, bool),
    Insert(String),
    Enter,
    Backspace,
    Delete,
    Toggle(Flag),
    SetKind(Kind),
    SelectAll,
    Undo,
    Redo,
    Copied(String),
    Preedit(Option<String>),
    /// Bild `block` auf Breite; `true` beim ersten Schritt eines Ziehens.
    Resize(usize, f32, bool),
}

/// Ausgelegter Block (Koordinaten relativ zum Widget).
pub struct Laid {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Je Span: unterstrichen, durchgestrichen.
    pub decor: Vec<(bool, bool)>,
}

#[derive(Default)]
pub struct Cache {
    width: f32,
    paragraphs: HashMap<u64, (Para, Vec<(bool, bool)>)>,
    pub built: usize,
}

#[derive(Default)]
struct State {
    cache: Cache,
    laid: Vec<Laid>,
    drag: Drag,
    goal_x: Option<f32>,
    modifiers: keyboard::Modifiers,
}

#[derive(Default, Clone, Copy)]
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
}

fn size_of(kind: Kind) -> f32 {
    if kind == Kind::Heading { HEADING } else { BODY }
}

fn indent_of(kind: Kind) -> f32 {
    match kind {
        Kind::Bullet | Kind::Number | Kind::Quote => INDENT,
        _ => 0.0,
    }
}

fn build(kind: Kind, runs: &[doc::Run], width: f32) -> (Para, Vec<(bool, bool)>) {
    let spans: Vec<Span<'_, (), Font>> = runs
        .iter()
        .map(|r| {
            let font = Font {
                weight: if r.style.bold || kind == Kind::Heading {
                    Weight::Bold
                } else {
                    Weight::Normal
                },
                style: if r.style.italic {
                    FontStyle::Italic
                } else {
                    FontStyle::Normal
                },
                ..Font::DEFAULT
            };
            let mut s = Span::new(r.text.as_str()).font(font);
            if r.style.link.is_some() {
                s = s.color(LINK);
            }
            s
        })
        .collect();
    let decor = runs
        .iter()
        .map(|r| (r.style.underline || r.style.link.is_some(), r.style.strike))
        .collect();
    let empty = [Span::new("")];
    let content: &[Span<'_, (), Font>] = if spans.is_empty() { &empty } else { &spans };
    let para = Para::with_spans(text::Text {
        content,
        bounds: Size::new(width, f32::INFINITY),
        size: Pixels(size_of(kind)),
        line_height: text::LineHeight::Relative(1.45),
        font: Font::DEFAULT,
        align_x: text::Alignment::Left,
        align_y: Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::WordOrGlyph,
    });
    (para, decor)
}

/// Legt alle Blöcke aus; unveränderte Blöcke (gleiche `id`, gleiche Breite) kommen aus dem Cache.
pub fn lay_out(doc: &Doc, width: f32, cache: &mut Cache) -> Vec<Laid> {
    if (cache.width - width).abs() > 0.5 {
        cache.paragraphs.clear();
        cache.width = width;
    }
    let mut y = 0.0;
    let mut out = Vec::with_capacity(doc.blocks.len());
    for block in &doc.blocks {
        let laid = match &block.content {
            Content::Text { kind, runs } => {
                let x = indent_of(*kind);
                let w = (width - x).max(10.0);
                let built = &mut cache.built;
                let (para, decor) = cache.paragraphs.entry(block.id).or_insert_with(|| {
                    *built += 1;
                    build(*kind, runs, w)
                });
                Laid {
                    x,
                    y,
                    w,
                    h: para.min_bounds().height,
                    decor: decor.clone(),
                }
            }
            Content::Image {
                width: iw, natural, ..
            } => {
                let w = iw.min(width);
                let h = w * natural.1 as f32 / natural.0.max(1) as f32;
                Laid {
                    x: 0.0,
                    y,
                    w,
                    h,
                    decor: Vec::new(),
                }
            }
        };
        y += laid.h + GAP;
        out.push(laid);
    }
    let ids: std::collections::HashSet<u64> = doc.blocks.iter().map(|b| b.id).collect();
    cache.paragraphs.retain(|id, _| ids.contains(id));
    out
}

pub fn paragraph<'c>(cache: &'c Cache, doc: &Doc, b: usize) -> Option<&'c Para> {
    cache.paragraphs.get(&doc.blocks[b].id).map(|(p, _)| p)
}

/// Zeile (Lauf) im Absatz: oben, Höhe, erster und letzter Byte-Versatz.
struct Line {
    top: f32,
    height: f32,
    start: usize,
    end: usize,
}

fn lines(para: &Para) -> Vec<Line> {
    let mut out = Vec::new();
    for run in para.buffer().layout_runs() {
        let start = run.glyphs.iter().map(|g| g.start).min().unwrap_or(0);
        let end = run.glyphs.iter().map(|g| g.end).max().unwrap_or(start);
        out.push(Line {
            top: run.line_top,
            height: run.line_height,
            start,
            end,
        });
    }
    if out.is_empty() {
        out.push(Line {
            top: 0.0,
            height: BODY * 1.45,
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
        .unwrap_or(lines.len() - 1)
}

/// Cursorpunkt (x, oben, Höhe) im Absatz.
pub fn caret(para: &Para, offset: usize) -> (f32, f32, f32) {
    let ls = lines(para);
    let i = line_of(&ls, offset);
    let run = para.buffer().layout_runs().nth(i);
    let x = run
        .as_ref()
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
                        .fold(None, |a: Option<f32>, v| Some(a.map_or(v, |a| a.max(v))))
                })
        })
        .unwrap_or(0.0);
    (x, ls[i].top, ls[i].height)
}

/// Treffer im Absatz → Byte-Versatz.
pub fn hit(para: &Para, point: Point, len: usize) -> usize {
    match para.buffer().hit(point.x, point.y) {
        Some(c) => c.index.min(len),
        None if point.y < 0.0 => 0,
        None => len,
    }
}

/// Position unter einem Punkt (relativ zum Widget).
fn pos_at(doc: &Doc, laid: &[Laid], cache: &Cache, p: Point) -> Pos {
    let b = laid
        .iter()
        .position(|l| p.y < l.y + l.h + GAP / 2.0)
        .unwrap_or(laid.len() - 1);
    let l = &laid[b];
    if doc.is_image(b) {
        return Pos::new(b, usize::from(p.x > l.x + l.w / 2.0));
    }
    match paragraph(cache, doc, b) {
        Some(para) => Pos::new(b, hit(para, Point::new(p.x - l.x, p.y - l.y), doc.len(b))),
        None => Pos::new(b, 0),
    }
}

/// Absoluter Cursorpunkt einer Position (relativ zum Widget).
pub fn caret_at(doc: &Doc, laid: &[Laid], cache: &Cache, p: Pos) -> Rectangle {
    let l = &laid[p.block];
    if doc.is_image(p.block) {
        let x = if p.offset == 0 { l.x } else { l.x + l.w };
        return Rectangle::new(Point::new(x, l.y), Size::new(1.5, l.h));
    }
    let (x, top, h) = paragraph(cache, doc, p.block)
        .map(|para| caret(para, p.offset))
        .unwrap_or((0.0, 0.0, BODY * 1.45));
    Rectangle::new(Point::new(l.x + x, l.y + top), Size::new(1.5, h))
}

pub struct Editor<'a, M> {
    doc: &'a Doc,
    images: &'a [adv_image::Handle],
    misspelled: &'a [&'a str],
    on_action: Box<dyn Fn(Action) -> M + 'a>,
}

impl<'a, M> Editor<'a, M> {
    pub fn new(
        doc: &'a Doc,
        images: &'a [adv_image::Handle],
        misspelled: &'a [&'a str],
        on_action: impl Fn(Action) -> M + 'a,
    ) -> Self {
        Editor {
            doc,
            images,
            misspelled,
            on_action: Box::new(on_action),
        }
    }

    /// Up/Down: Zeile darüber/darunter an der Ziel-x-Position, über Blockgrenzen (Bilder werden
    /// übersprungen).
    fn vertical(&self, st: &State, from: Pos, down: bool, goal: f32) -> Pos {
        let doc = self.doc;
        let mut b = from.block;
        let mut target_line: Option<usize> = None;
        if let Some(para) = paragraph(&st.cache, doc, b) {
            let ls = lines(para);
            let i = line_of(&ls, from.offset);
            if down && i + 1 < ls.len() {
                target_line = Some(i + 1);
            } else if !down && i > 0 {
                target_line = Some(i - 1);
            }
        }
        if target_line.is_none() {
            loop {
                if down {
                    if b + 1 >= doc.blocks.len() {
                        return Pos::new(b, doc.len(b));
                    }
                    b += 1;
                } else {
                    if b == 0 {
                        return Pos::new(0, 0);
                    }
                    b -= 1;
                }
                if !doc.is_image(b) {
                    break;
                }
            }
        }
        let para = paragraph(&st.cache, doc, b).expect("Textblock ausgelegt");
        let ls = lines(para);
        let i = target_line.unwrap_or(if down { 0 } else { ls.len() - 1 });
        let l = &st.laid[b];
        let y = ls[i].top + ls[i].height / 2.0;
        Pos::new(b, hit(para, Point::new(goal - l.x, y), doc.len(b)))
    }

    fn line_edge(&self, st: &State, from: Pos, end: bool) -> Pos {
        let Some(para) = paragraph(&st.cache, self.doc, from.block) else {
            return Pos::new(from.block, usize::from(end));
        };
        let ls = lines(para);
        let i = line_of(&ls, from.offset);
        let text = self.doc.text(from.block);
        let offset = if end {
            // Vor dem Leerzeichen am weichen Umbruch stehen bleiben.
            let e = ls[i].end;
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

    fn horizontal(&self, from: Pos, right: bool, word: bool) -> Pos {
        let doc = self.doc;
        let text = doc.text(from.block);
        let len = doc.len(from.block);
        if right {
            if from.offset >= len {
                return if from.block + 1 < doc.blocks.len() {
                    Pos::new(from.block + 1, 0)
                } else {
                    from
                };
            }
            if doc.is_image(from.block) {
                return Pos::new(from.block, 1);
            }
            let o = if word {
                doc::next_word(&text, from.offset)
            } else {
                doc::next_grapheme(&text, from.offset)
            };
            Pos::new(from.block, o)
        } else {
            if from.offset == 0 {
                return if from.block > 0 {
                    Pos::new(from.block - 1, doc.len(from.block - 1))
                } else {
                    from
                };
            }
            if doc.is_image(from.block) {
                return Pos::new(from.block, 0);
            }
            let o = if word {
                doc::prev_word(&text, from.offset)
            } else {
                doc::prev_grapheme(&text, from.offset)
            };
            Pos::new(from.block, o)
        }
    }

    fn image_selected(&self, b: usize) -> bool {
        let (from, to) = self.doc.selection();
        from <= Pos::new(b, 0) && Pos::new(b, 1) <= to
    }
}

impl<M> Widget<M, Theme, Renderer> for Editor<'_, M> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let st = tree.state.downcast_mut::<State>();
        let width = limits.max().width;
        st.laid = lay_out(self.doc, width, &mut st.cache);
        let height = st.laid.last().map(|l| l.y + l.h).unwrap_or(0.0);
        layout::Node::new(Size::new(width, height))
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
        let st = tree.state.downcast_ref::<State>();
        let doc = self.doc;
        let origin = layout.bounds().position();
        let (from, to) = doc.selection();
        let mut number = 0;
        for (b, l) in st.laid.iter().enumerate() {
            let bounds = Rectangle::new(
                Point::new(origin.x + l.x, origin.y + l.y),
                Size::new(l.w, l.h),
            );
            let kind = match &doc.blocks[b].content {
                Content::Text { kind, .. } => Some(*kind),
                Content::Image { .. } => None,
            };
            number = if kind == Some(Kind::Number) {
                number + 1
            } else {
                0
            };
            if bounds.y > viewport.y + viewport.height || bounds.y + bounds.height < viewport.y {
                continue;
            }
            match &doc.blocks[b].content {
                Content::Image { image, .. } => {
                    if let Some(handle) = self.images.get(*image) {
                        renderer.draw_image(
                            adv_image::Image {
                                handle: handle.clone(),
                                filter_method: adv_image::FilterMethod::Linear,
                                rotation: iced::Radians(0.0),
                                border_radius: Default::default(),
                                opacity: 1.0,
                                snap: true,
                            },
                            bounds,
                            *viewport,
                        );
                    }
                    if self.image_selected(b) {
                        // Iced zeichnet je Ebene erst Flächen, dann Bilder, dann Text: Rahmen
                        // und Griff über dem Bild brauchen eine eigene Ebene.
                        let frame = bounds.expand(HANDLE);
                        renderer.with_layer(frame, |renderer| {
                            renderer.fill_quad(
                                Quad {
                                    bounds,
                                    border: Border {
                                        color: ACCENT,
                                        width: 2.0,
                                        radius: 0.0.into(),
                                    },
                                    ..Quad::default()
                                },
                                Background::Color(Color::TRANSPARENT),
                            );
                            renderer.fill_quad(
                                Quad {
                                    bounds: handle_rect(bounds),
                                    border: Border {
                                        color: Color::WHITE,
                                        width: 1.0,
                                        radius: 2.0.into(),
                                    },
                                    ..Quad::default()
                                },
                                Background::Color(ACCENT),
                            );
                        });
                    }
                }
                Content::Text { kind, .. } => {
                    let Some(para) = paragraph(&st.cache, doc, b) else {
                        continue;
                    };
                    // Listenzeichen und Zitatbalken.
                    match kind {
                        Kind::Bullet | Kind::Number => {
                            let mark = if *kind == Kind::Bullet {
                                "•".to_owned()
                            } else {
                                format!("{number}.")
                            };
                            renderer.fill_text(
                                text::Text {
                                    content: mark,
                                    bounds: Size::new(INDENT, BODY * 1.45),
                                    size: Pixels(BODY),
                                    line_height: text::LineHeight::Relative(1.45),
                                    font: Font::DEFAULT,
                                    align_x: text::Alignment::Left,
                                    align_y: Vertical::Top,
                                    shaping: text::Shaping::Advanced,
                                    wrapping: text::Wrapping::None,
                                },
                                Point::new(origin.x + 6.0, bounds.y),
                                Color::from_rgb(0.3, 0.3, 0.3),
                                *viewport,
                            );
                        }
                        Kind::Quote => renderer.fill_quad(
                            Quad {
                                bounds: Rectangle::new(
                                    Point::new(origin.x + 8.0, bounds.y),
                                    Size::new(3.0, bounds.height),
                                ),
                                ..Quad::default()
                            },
                            Background::Color(Color::from_rgb(0.8, 0.8, 0.8)),
                        ),
                        _ => {}
                    }
                    // Auswahl.
                    if from.block <= b && b <= to.block && from != to {
                        let s = if b == from.block { from.offset } else { 0 };
                        let e = if b == to.block { to.offset } else { doc.len(b) };
                        let (cs, ce) = (
                            cosmic_text::Cursor::new(0, s),
                            cosmic_text::Cursor::new(0, e),
                        );
                        for run in para.buffer().layout_runs() {
                            if let Some((x, w)) = run.highlight(cs, ce) {
                                renderer.fill_quad(
                                    Quad {
                                        bounds: Rectangle::new(
                                            Point::new(bounds.x + x, bounds.y + run.line_top),
                                            Size::new(w.max(4.0), run.line_height),
                                        ),
                                        ..Quad::default()
                                    },
                                    Background::Color(SELECTION),
                                );
                            }
                        }
                    }
                    renderer.fill_paragraph(
                        para,
                        bounds.position(),
                        Color::from_rgb(0.12, 0.12, 0.12),
                        *viewport,
                    );
                    // Unter-/Durchstreichen und Rechtschreib-Wellen aus den Glyphen.
                    let text = doc.text(b);
                    let wrong: Vec<std::ops::Range<usize>> = self
                        .misspelled
                        .iter()
                        .flat_map(|w| {
                            text.match_indices(w)
                                .map(|(i, m)| i..i + m.len())
                                .collect::<Vec<_>>()
                        })
                        .collect();
                    for run in para.buffer().layout_runs() {
                        for g in run.glyphs {
                            let (under, strike) =
                                l.decor.get(g.metadata).copied().unwrap_or_default();
                            let base = bounds.y + run.line_y;
                            let mut line = |y: f32, h: f32, c: Color| {
                                renderer.fill_quad(
                                    Quad {
                                        bounds: Rectangle::new(
                                            Point::new(bounds.x + g.x, y),
                                            Size::new(g.w, h),
                                        ),
                                        ..Quad::default()
                                    },
                                    Background::Color(c),
                                );
                            };
                            if under {
                                line(base + 2.0, 1.0, LINK);
                            }
                            if strike {
                                line(base - g.font_size * 0.3, 1.0, Color::BLACK);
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
                                                    bounds.x + x,
                                                    base + 2.5 + if up { 0.0 } else { 1.2 },
                                                ),
                                                Size::new(2.0, 1.2),
                                            ),
                                            ..Quad::default()
                                        },
                                        Background::Color(SPELL),
                                    );
                                    x += 2.0;
                                }
                            }
                        }
                    }
                }
            }
        }
        // Cursor.
        if !doc.has_selection() && !doc.is_image(doc.head.block) {
            let c = caret_at(doc, &st.laid, &st.cache, doc.head);
            renderer.fill_quad(
                Quad {
                    bounds: Rectangle::new(origin + iced::Vector::new(c.x, c.y), c.size()),
                    ..Quad::default()
                },
                Background::Color(ACCENT),
            );
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let st = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let doc = self.doc;
        let publish = |shell: &mut Shell<'_, M>, a: Action| {
            shell.publish((self.on_action)(a));
            shell.capture_event();
        };
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(p) = cursor.position_in(bounds) else {
                    return;
                };
                let pos = pos_at(doc, &st.laid, &st.cache, p);
                if doc.is_image(pos.block) {
                    let l = &st.laid[pos.block];
                    let abs = Rectangle::new(Point::new(l.x, l.y), Size::new(l.w, l.h));
                    if self.image_selected(pos.block) && handle_rect(abs).contains(p) {
                        st.drag = Drag::Resize {
                            block: pos.block,
                            start_w: l.w,
                            start_x: p.x,
                            first: true,
                        };
                        shell.capture_event();
                        return;
                    }
                    publish(shell, Action::Move(Pos::new(pos.block, 0), false));
                    publish(shell, Action::Move(Pos::new(pos.block, 1), true));
                    return;
                }
                st.drag = Drag::Select;
                st.goal_x = None;
                publish(shell, Action::Move(pos, st.modifiers.shift()));
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => match st.drag {
                Drag::Select => {
                    if let Some(p) = cursor.position_from(bounds.position()) {
                        let pos = pos_at(doc, &st.laid, &st.cache, p);
                        publish(shell, Action::Move(pos, true));
                    }
                }
                Drag::Resize {
                    block,
                    start_w,
                    start_x,
                    first,
                } => {
                    if let Some(p) = cursor.position_from(bounds.position()) {
                        let w = (start_w + p.x - start_x).clamp(40.0, bounds.width);
                        publish(shell, Action::Resize(block, w, first));
                        st.drag = Drag::Resize {
                            block,
                            start_w,
                            start_x,
                            first: false,
                        };
                    }
                }
                Drag::None => {}
            },
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                st.drag = Drag::None;
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modifiers,
                text,
                ..
            }) => {
                let shift = modifiers.shift();
                let ctrl = modifiers.command();
                let head = doc.head;
                let mut keep_goal = false;
                let action = match key.as_ref() {
                    Key::Named(Named::ArrowLeft) if doc.has_selection() && !shift => {
                        Some(Action::Move(doc.selection().0, false))
                    }
                    Key::Named(Named::ArrowRight) if doc.has_selection() && !shift => {
                        Some(Action::Move(doc.selection().1, false))
                    }
                    Key::Named(Named::ArrowLeft) => {
                        Some(Action::Move(self.horizontal(head, false, ctrl), shift))
                    }
                    Key::Named(Named::ArrowRight) => {
                        Some(Action::Move(self.horizontal(head, true, ctrl), shift))
                    }
                    Key::Named(n @ (Named::ArrowUp | Named::ArrowDown)) => {
                        let c = caret_at(doc, &st.laid, &st.cache, head);
                        let goal = *st.goal_x.get_or_insert(c.x);
                        keep_goal = true;
                        Some(Action::Move(
                            self.vertical(st, head, n == Named::ArrowDown, goal),
                            shift,
                        ))
                    }
                    Key::Named(Named::Home) if ctrl => Some(Action::Move(Pos::default(), shift)),
                    Key::Named(Named::End) if ctrl => Some(Action::Move(doc.end(), shift)),
                    Key::Named(Named::Home) => {
                        Some(Action::Move(self.line_edge(st, head, false), shift))
                    }
                    Key::Named(Named::End) => {
                        Some(Action::Move(self.line_edge(st, head, true), shift))
                    }
                    Key::Named(Named::Enter) => Some(Action::Enter),
                    Key::Named(Named::Backspace) => Some(Action::Backspace),
                    Key::Named(Named::Delete) => Some(Action::Delete),
                    Key::Character(c) if ctrl => match c.to_lowercase().as_str() {
                        "b" => Some(Action::Toggle(Flag::Bold)),
                        "i" => Some(Action::Toggle(Flag::Italic)),
                        "u" => Some(Action::Toggle(Flag::Underline)),
                        "a" => Some(Action::SelectAll),
                        "z" if shift => Some(Action::Redo),
                        "z" => Some(Action::Undo),
                        "y" => Some(Action::Redo),
                        "c" => {
                            let t = doc.selected_text();
                            clipboard.write(iced::advanced::clipboard::Kind::Standard, t.clone());
                            Some(Action::Copied(t))
                        }
                        _ => None,
                    },
                    _ => text
                        .as_ref()
                        .filter(|t| !ctrl && t.chars().all(|c| !c.is_control()))
                        .map(|t| Action::Insert(t.to_string())),
                };
                if !keep_goal {
                    st.goal_x = None;
                }
                if let Some(a) = action {
                    publish(shell, a);
                }
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => st.modifiers = *m,
            Event::InputMethod(ime) => match ime {
                input_method::Event::Preedit(t, _) => {
                    let t = (!t.is_empty()).then(|| t.clone());
                    publish(shell, Action::Preedit(t));
                }
                input_method::Event::Commit(t) => {
                    publish(shell, Action::Preedit(None));
                    publish(shell, Action::Insert(t.clone()));
                }
                _ => {}
            },
            Event::Window(window::Event::RedrawRequested(_)) => {
                let c = caret_at(doc, &st.laid, &st.cache, doc.head);
                let cursor =
                    Rectangle::new(bounds.position() + iced::Vector::new(c.x, c.y), c.size());
                shell.request_input_method(&InputMethod::Enabled {
                    cursor,
                    purpose: Purpose::Normal,
                    preedit: doc.preedit.as_deref().map(|p| Preedit {
                        content: p,
                        selection: None,
                        text_size: Some(Pixels(BODY)),
                    }),
                });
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
        let Some(p) = cursor.position_in(layout.bounds()) else {
            return mouse::Interaction::None;
        };
        if let Drag::Resize { .. } = st.drag {
            return mouse::Interaction::ResizingHorizontally;
        }
        let pos = pos_at(self.doc, &st.laid, &st.cache, p);
        if self.doc.is_image(pos.block) {
            let l = &st.laid[pos.block];
            let r = Rectangle::new(Point::new(l.x, l.y), Size::new(l.w, l.h));
            if self.image_selected(pos.block) && handle_rect(r).contains(p) {
                return mouse::Interaction::ResizingHorizontally;
            }
            return mouse::Interaction::Pointer;
        }
        mouse::Interaction::Text
    }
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

impl<'a, M: 'a> From<Editor<'a, M>> for Element<'a, M, Theme, Renderer> {
    fn from(e: Editor<'a, M>) -> Self {
        Element::new(e)
    }
}
