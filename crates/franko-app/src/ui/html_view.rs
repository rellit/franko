//! HTML-Mail als Kacheln (M05): Das Widget zeigt die Bilder, die der Render-Thread geliefert hat,
//! und meldet, was es braucht – seine Breite (für das Layout), die sichtbaren Kacheln, den
//! Mauszeiger über dem Dokument (für das Linkziel in der Statuszeile) und Klicks.
//!
//! Fehlende Kacheln bleiben weiß, bis sie da sind.

use std::collections::BTreeMap;

use franko_html::TILE_HEIGHT;
use iced::advanced::image::{self as advanced_image, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell};
use iced::widget::image::Handle;
use iced::{
    Border, Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, mouse, window,
};

/// Zeiger muss sich so weit bewegen, bevor eine neue Linkabfrage rausgeht.
const POINTER_STEP: f32 = 3.0;

pub struct HtmlView<'a, Message> {
    /// Höhe des Dokuments (logische Pixel).
    height: f32,
    /// Breite, für die das Dokument gelayoutet ist.
    content_width: f32,
    /// Was das Modell zuletzt von dieser Anzeige weiß: Breite und sichtbare Kacheln. Weicht es
    /// vom Gemessenen ab, meldet das Widget neu – auch wenn es selbst nichts geändert hat (eine
    /// andere Anzeige derselben Mail kann dazwischen gemeldet haben).
    known: Known,
    tiles: &'a BTreeMap<u32, Handle>,
    /// Liegt der Zeiger auf einem Link? (Handzeiger)
    on_link: bool,
    paper: Color,
    border: Color,
    on_width: Box<dyn Fn(f32) -> Message + 'a>,
    on_visible: Box<dyn Fn(u32, u32) -> Message + 'a>,
    on_pointer: Box<dyn Fn(Option<Point>) -> Message + 'a>,
    on_click: Box<dyn Fn(Point) -> Message + 'a>,
}

/// Stand des Modells zu einer Anzeige (siehe [`HtmlView`]).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Known {
    pub width: Option<f32>,
    pub range: Option<(u32, u32)>,
}

impl Known {
    /// Was die Anzeige beim Zeichnen melden muss: ihre Breite und die sichtbaren Kacheln, soweit
    /// sie vom Stand des Modells abweichen. Hängt nur vom Modell ab, nicht von früheren
    /// Meldungen dieser Anzeige – so heilt sie sich selbst, wenn das Modell inzwischen etwas
    /// anderes gehört hat.
    pub fn reports(
        &self,
        bounds: Rectangle,
        viewport: Rectangle,
        height: f32,
    ) -> (Option<f32>, Option<(u32, u32)>) {
        let width = self
            .width
            .is_none_or(|w| (w - bounds.width).abs() > 0.5)
            .then_some(bounds.width);
        let range =
            visible_tiles(bounds, viewport, height).filter(|range| self.range != Some(*range));
        (width, range)
    }
}

impl<'a, Message> HtmlView<'a, Message> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        height: f32,
        content_width: f32,
        known: Known,
        tiles: &'a BTreeMap<u32, Handle>,
        on_link: bool,
        paper: Color,
        border: Color,
        on_width: impl Fn(f32) -> Message + 'a,
        on_visible: impl Fn(u32, u32) -> Message + 'a,
        on_pointer: impl Fn(Option<Point>) -> Message + 'a,
        on_click: impl Fn(Point) -> Message + 'a,
    ) -> Self {
        Self {
            height: height.max(1.0),
            content_width,
            known,
            tiles,
            on_link,
            paper,
            border,
            on_width: Box::new(on_width),
            on_visible: Box::new(on_visible),
            on_pointer: Box::new(on_pointer),
            on_click: Box::new(on_click),
        }
    }
}

/// Welche Kacheln im sichtbaren Bereich liegen (erste, letzte).
pub fn visible_tiles(bounds: Rectangle, viewport: Rectangle, height: f32) -> Option<(u32, u32)> {
    let visible = bounds.intersection(&viewport)?;
    let top = (visible.y - bounds.y).max(0.0);
    let bottom = (visible.y + visible.height - bounds.y).min(height);
    if bottom <= top {
        return None;
    }
    let first = (top / TILE_HEIGHT).floor() as u32;
    let last = ((bottom - 0.01) / TILE_HEIGHT).floor() as u32;
    Some((first, last.max(first)))
}

#[derive(Default)]
struct State {
    pointer: Option<Point>,
    pressed: Option<Point>,
}

impl<Message> Widget<Message, Theme, Renderer> for HtmlView<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(self.height))
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Length::Fill, self.height)
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        let width = self.content_width.min(bounds.width).max(1.0);
        let paper = Rectangle::new(bounds.position(), Size::new(width, bounds.height));
        renderer.fill_quad(
            renderer::Quad {
                bounds: paper,
                border: Border {
                    color: self.border,
                    width: 0.0,
                    radius: 0.0.into(),
                },
                ..renderer::Quad::default()
            },
            self.paper,
        );
        for (index, handle) in self.tiles {
            let top = *index as f32 * TILE_HEIGHT;
            if top >= self.height {
                continue;
            }
            let tile = Rectangle::new(
                Point::new(bounds.x, bounds.y + top),
                Size::new(self.content_width, (self.height - top).min(TILE_HEIGHT)),
            );
            if !tile.intersects(&clip) {
                continue;
            }
            renderer.draw_image(
                advanced_image::Image::new(handle.clone())
                    .filter_method(advanced_image::FilterMethod::Linear)
                    .snap(true),
                tile,
                clip,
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
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        if let Event::Window(window::Event::RedrawRequested(_)) = event {
            let (width, range) = self.known.reports(bounds, *viewport, self.height);
            if let Some(width) = width {
                shell.publish((self.on_width)(width));
            }
            if let Some((first, last)) = range {
                shell.publish((self.on_visible)(first, last));
            }
            return;
        }
        let inside = cursor
            .position_in(bounds)
            .filter(|p| p.x <= self.content_width && p.y <= self.height);
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Mouse(mouse::Event::CursorLeft) => match (inside, state.pointer) {
                (Some(p), Some(last)) if p.distance(last) < POINTER_STEP => {}
                (Some(p), _) => {
                    state.pointer = Some(p);
                    shell.publish((self.on_pointer)(Some(p)));
                }
                (None, Some(_)) => {
                    state.pointer = None;
                    shell.publish((self.on_pointer)(None));
                }
                (None, None) => {}
            },
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                state.pressed = inside;
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let (Some(start), Some(end)) = (state.pressed.take(), inside)
                    && start.distance(end) < 6.0
                {
                    shell.publish((self.on_click)(end));
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.on_link && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
}

impl<'a, Message: 'a> From<HtmlView<'a, Message>> for Element<'a, Message> {
    fn from(widget: HtmlView<'a, Message>) -> Self {
        Element::new(widget)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_range_follows_the_viewport() {
        let bounds = Rectangle::new(Point::new(0.0, 100.0), Size::new(600.0, 2000.0));
        let view = |y: f32, h: f32| Rectangle::new(Point::new(0.0, y), Size::new(600.0, h));
        // Oberer Rand des Dokuments bei y = 100, Fenster 0..800 → Dokument 0..700.
        assert_eq!(
            visible_tiles(bounds, view(0.0, 800.0), 2000.0),
            Some((0, 1))
        );
        // Weiter unten: Dokument 900..1700.
        assert_eq!(
            visible_tiles(bounds, view(1000.0, 800.0), 2000.0),
            Some((1, 3))
        );
        // Ganz am Ende: Dokument hört bei 2000 auf.
        assert_eq!(
            visible_tiles(bounds, view(1900.0, 800.0), 2000.0),
            Some((3, 3))
        );
        assert_eq!(visible_tiles(bounds, view(3000.0, 800.0), 2000.0), None);
    }
    /// B6: Gemeldet wird gegen den Stand des Modells. Hat eine andere Anzeige dazwischen eine
    /// schmale Breite und nur die erste Kachel gemeldet, meldet diese Anzeige beides neu.
    #[test]
    fn reports_follow_the_model_not_the_last_report() {
        let bounds = Rectangle::new(Point::new(0.0, 100.0), Size::new(600.0, 2000.0));
        let viewport = Rectangle::new(Point::ORIGIN, Size::new(600.0, 800.0));
        assert_eq!(
            Known::default().reports(bounds, viewport, 2000.0),
            (Some(600.0), Some((0, 1))),
            "noch nie gemeldet"
        );
        let settled = Known {
            width: Some(600.2),
            range: Some((0, 1)),
        };
        assert_eq!(
            settled.reports(bounds, viewport, 2000.0),
            (None, None),
            "Modell kennt den Stand (Rundung zählt nicht)"
        );
        let foreign = Known {
            width: Some(171.0),
            range: Some((0, 0)),
        };
        assert_eq!(
            foreign.reports(bounds, viewport, 2000.0),
            (Some(600.0), Some((0, 1))),
            "fremde Meldung dazwischen"
        );
    }
}
