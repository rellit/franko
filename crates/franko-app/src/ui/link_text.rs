//! Text mit anklickbaren Links, der das Linkziel beim Überfahren meldet (Statuszeile).
//!
//! `rich_text` aus Iced kann Links anklicken, meldet aber nicht, welcher Link unter dem Zeiger
//! liegt. Dieses Widget macht beides: Klick → `on_click(ziel)`, Zeiger auf einem Link →
//! `on_hover(Some(ziel))`, Zeiger weg → `on_hover(None)`.

use std::hash::{DefaultHasher, Hash, Hasher};

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::{self, Paragraph as _, Renderer as _};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell};
use iced::alignment::Vertical;
use iced::widget::text::{Alignment, LineHeight, Shaping, Wrapping};
use iced::{
    Color, Element, Event, Font, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector,
    mouse,
};

type Paragraph = <Renderer as text::Renderer>::Paragraph;
type Span<'a> = text::Span<'a, String, Font>;

/// Ein Textblock aus Stücken, von denen manche Links sind.
pub struct LinkText<'a, Message> {
    spans: Vec<Span<'a>>,
    /// Der ganze Text (für Widget-Operationen: Tests, Barrierefreiheit).
    plain: String,
    hash: u64,
    size: f32,
    font: Font,
    color: Color,
    on_click: Box<dyn Fn(String) -> Message + 'a>,
    on_hover: Box<dyn Fn(Option<String>) -> Message + 'a>,
}

impl<'a, Message> LinkText<'a, Message> {
    /// `pieces`: Text und optionales Linkziel. Links erscheinen in `link_color`, unterstrichen.
    pub fn new(
        pieces: &'a [(String, Option<String>)],
        size: f32,
        font: Font,
        color: Color,
        link_color: Color,
        on_click: impl Fn(String) -> Message + 'a,
        on_hover: impl Fn(Option<String>) -> Message + 'a,
    ) -> Self {
        let mut hasher = DefaultHasher::new();
        size.to_bits().hash(&mut hasher);
        let spans = pieces
            .iter()
            .map(|(text, link)| {
                text.hash(&mut hasher);
                link.hash(&mut hasher);
                let span = Span::new(text.as_str()).font(font);
                match link {
                    Some(target) => span.link(target.clone()).color(link_color).underline(true),
                    None => span,
                }
            })
            .collect();
        Self {
            spans,
            plain: pieces.iter().map(|(text, _)| text.as_str()).collect(),
            hash: hasher.finish(),
            size,
            font,
            color,
            on_click: Box::new(on_click),
            on_hover: Box::new(on_hover),
        }
    }

    /// Hebt Bereiche hervor (Suchtreffer): Byte-Bereiche im ganzen Text, an Zeichengrenzen.
    pub fn mark(mut self, marks: &[std::ops::Range<usize>], background: Color) -> Self {
        if marks.is_empty() {
            return self;
        }
        let mut hasher = DefaultHasher::new();
        self.hash.hash(&mut hasher);
        let mut out = Vec::with_capacity(self.spans.len() + 2 * marks.len());
        let mut start = 0;
        for span in std::mem::take(&mut self.spans) {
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
                let mut piece = span.clone();
                piece.text = match &span.text {
                    std::borrow::Cow::Borrowed(t) => std::borrow::Cow::Borrowed(&t[a..b]),
                    std::borrow::Cow::Owned(t) => std::borrow::Cow::Owned(t[a..b].to_owned()),
                };
                if marks
                    .iter()
                    .any(|m| m.start <= start + a && start + b <= m.end)
                {
                    (start + a, start + b).hash(&mut hasher);
                    piece = piece.background(background);
                }
                out.push(piece);
            }
            start = end;
        }
        self.spans = out;
        self.hash = hasher.finish();
        self
    }

    fn link_at(&self, state: &State, point: Point) -> Option<usize> {
        let span = state.paragraph.hit_span(point)?;
        self.spans.get(span)?.link.as_ref().map(|_| span)
    }
}

#[derive(Default)]
struct State {
    paragraph: Paragraph,
    /// Inhalt und Breite, für die `paragraph` gilt.
    key: Option<(u64, u32)>,
    hovered: Option<usize>,
    pressed: Option<usize>,
}

impl<Message> Widget<Message, Theme, Renderer> for LinkText<'_, Message> {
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
        _tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        operation.text(None, layout.bounds(), &self.plain);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<State>();
        layout::sized(limits, Length::Fill, Length::Shrink, |limits| {
            let bounds = limits.max();
            let key = (self.hash, bounds.width.to_bits());
            if state.key != Some(key) {
                state.paragraph = Paragraph::with_spans(text::Text {
                    content: self.spans.as_slice(),
                    bounds,
                    size: Pixels(self.size),
                    line_height: LineHeight::default(),
                    font: self.font,
                    align_x: Alignment::Default,
                    align_y: Vertical::Top,
                    shaping: Shaping::Advanced,
                    wrapping: Wrapping::WordOrGlyph,
                });
                state.key = Some(key);
            }
            state.paragraph.min_bounds()
        })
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
        let translation = bounds.position() - Point::ORIGIN;
        let line_height = LineHeight::default().to_absolute(Pixels(self.size)).0;
        let baseline = self.size + (line_height - self.size) / 2.0;
        // Hervorhebungen hinter dem Text.
        for (index, span) in self.spans.iter().enumerate() {
            let Some(highlight) = span.highlight else {
                continue;
            };
            for region in state.paragraph.span_bounds(index) {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle::new(region.position() + translation, region.size()),
                        border: highlight.border,
                        ..renderer::Quad::default()
                    },
                    highlight.background,
                );
            }
        }
        for (index, span) in self.spans.iter().enumerate() {
            if span.link.is_none() {
                continue;
            }
            let color = span.color.unwrap_or(self.color);
            // Unter dem Zeiger etwas kräftiger unterstrichen.
            let thickness = if state.hovered == Some(index) {
                2.0
            } else {
                1.0
            };
            for region in state.paragraph.span_bounds(index) {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle::new(
                            region.position()
                                + translation
                                + Vector::new(0.0, baseline - self.size * 0.08),
                            Size::new(region.width, thickness),
                        ),
                        ..renderer::Quad::default()
                    },
                    color,
                );
            }
        }
        renderer.fill_paragraph(&state.paragraph, bounds.position(), self.color, *viewport);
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
        let hovered = cursor
            .position_in(layout.bounds())
            .and_then(|p| self.link_at(state, p));
        if hovered != state.hovered {
            state.hovered = hovered;
            let target = hovered.and_then(|i| self.spans[i].link.clone());
            shell.publish((self.on_hover)(target));
            shell.request_redraw();
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if hovered.is_some() {
                    state.pressed = hovered;
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(index) = state.pressed.take()
                    && hovered == Some(index)
                    && let Some(target) = self.spans[index].link.clone()
                {
                    shell.publish((self.on_click)(target));
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if tree.state.downcast_ref::<State>().hovered.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
}

impl<'a, Message: 'a> From<LinkText<'a, Message>> for Element<'a, Message> {
    fn from(widget: LinkText<'a, Message>) -> Self {
        Element::new(widget)
    }
}
