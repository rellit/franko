//! Bildlaufleiste, deren Griff nie kleiner als [`MIN_GRIP`] wird.
//!
//! Iced verkleinert den Griff bei langen Listen bis auf 2 px; dann trifft man ihn kaum noch.
//! [`grip`] legt sich um ein `scrollable`, macht dessen senkrechten Griff unsichtbar und
//! zeichnet einen eigenen mit Mindesthöhe. Ziehen und Klicken in die Leiste übernimmt der
//! Griff selbst und verschiebt das `scrollable` über eine Operation; das `scrollable` meldet
//! die neue Lage wie gewohnt per `on_scroll` (beim nächsten Neuzeichnen). Mausrad, Tastatur
//! und alles andere gehen unverändert an das `scrollable`.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::operation::Scrollable as ScrollState;
use iced::advanced::widget::operation::scrollable::AbsoluteOffset;
use iced::advanced::widget::{Id, Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay};
use iced::widget::scrollable::{self, Rail, Scrollable, Scroller, Status};
use iced::{
    Background, Border, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector,
    mouse,
};

/// Mindesthöhe des Griffs.
pub const MIN_GRIP: f32 = 24.0;
/// Breite der Leiste, wie die von Iced (`Scrollbar::default`).
pub const WIDTH: f32 = 10.0;

/// Farben des Griffs (aus den Design-Tokens).
#[derive(Debug, Clone, Copy)]
pub struct Colors {
    pub grip: Color,
    /// Beim Überfahren und Ziehen.
    pub active: Color,
}

/// Legt den Griff um ein senkrechtes `scrollable`.
pub fn grip<'a, M: 'a>(content: Scrollable<'a, M>, colors: Colors) -> Element<'a, M> {
    Element::new(Grip {
        content: content.style(hidden_rail).into(),
        colors,
    })
}

/// Der Stil von Iced, nur ohne sichtbare senkrechte Leiste.
fn hidden_rail(theme: &Theme, status: Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    style.vertical_rail = Rail {
        background: None,
        border: Border::default(),
        scroller: Scroller {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
        },
    };
    style
}

/// Höhen des `scrollable`: sichtbarer Bereich, Inhalt, aktuelle Verschiebung.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Metrics {
    pub viewport: f32,
    pub content: f32,
    pub offset: f32,
}

impl Metrics {
    fn max_offset(&self) -> f32 {
        (self.content - self.viewport).max(0.0)
    }
}

/// Lage und Höhe des Griffs in einer Leiste von `track_y` bis `track_y + track_h`; `None`, wenn
/// nichts zu scrollen ist.
pub fn grip_span(track_y: f32, track_h: f32, m: Metrics) -> Option<(f32, f32)> {
    if m.content <= m.viewport || m.content <= 0.0 || track_h <= 0.0 {
        return None;
    }
    let h = (track_h * m.viewport / m.content)
        .max(MIN_GRIP)
        .min(track_h);
    let ratio = (m.offset / m.max_offset()).clamp(0.0, 1.0);
    Some((track_y + (track_h - h) * ratio, h))
}

/// Verschiebung, wenn die Oberkante des Griffs bei `top` liegen soll.
pub fn offset_for(top: f32, track_y: f32, track_h: f32, grip_h: f32, m: Metrics) -> f32 {
    let free = track_h - grip_h;
    if free <= 0.0 {
        return 0.0;
    }
    ((top - track_y) / free).clamp(0.0, 1.0) * m.max_offset()
}

struct Grip<'a, M> {
    content: Element<'a, M>,
    colors: Colors,
}

#[derive(Default)]
struct State {
    metrics: Option<Metrics>,
    /// Abstand des Mauszeigers von der Oberkante des Griffs während des Ziehens.
    grabbed: Option<f32>,
}

/// Liest die Höhen des `scrollable` aus, ohne in dessen Inhalt hinabzusteigen.
struct Read(Option<Metrics>);

impl Operation for Read {
    fn traverse(&mut self, _operate: &mut dyn FnMut(&mut dyn Operation)) {}

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn ScrollState,
    ) {
        if self.0.is_none() {
            self.0 = Some(Metrics {
                viewport: bounds.height,
                content: content_bounds.height,
                offset: translation.y,
            });
        }
    }
}

/// Verschiebt das `scrollable` senkrecht.
struct ScrollTo(Option<f32>);

impl Operation for ScrollTo {
    fn traverse(&mut self, _operate: &mut dyn FnMut(&mut dyn Operation)) {}

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        _bounds: Rectangle,
        _content_bounds: Rectangle,
        _translation: Vector,
        state: &mut dyn ScrollState,
    ) {
        if let Some(y) = self.0.take() {
            state.scroll_to(AbsoluteOffset {
                x: None,
                y: Some(y),
            });
        }
    }
}

/// Die Leiste am rechten Rand.
fn track(bounds: Rectangle) -> Rectangle {
    Rectangle {
        x: bounds.x + bounds.width - WIDTH,
        y: bounds.y,
        width: WIDTH,
        height: bounds.height,
    }
}

impl<M> Grip<'_, M> {
    fn read(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
    ) -> Option<Metrics> {
        let mut op = Read(None);
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, &mut op);
        op.0
    }

    fn scroll_to(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, y: f32) {
        let mut op = ScrollTo(Some(y));
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, &mut op);
    }
}

impl<M> Widget<M, Theme, Renderer> for Grip<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let node = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let metrics = self.read(tree, Layout::new(&node), renderer);
        tree.state.downcast_mut::<State>().metrics = metrics;
        node
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let bar = track(bounds);
        let state = tree.state.downcast_ref::<State>();
        let span = state
            .metrics
            .and_then(|m| grip_span(bar.y, bar.height, m).map(|s| (m, s)));
        let grabbed = state.grabbed;

        if let Some((m, (top, h))) = span {
            let target = match event {
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                    cursor.position_over(bar).map(|p| {
                        // Auf den Griff: dort festhalten; daneben: Griff mittig unter den Zeiger.
                        let grab = if (top..top + h).contains(&p.y) {
                            p.y - top
                        } else {
                            h / 2.0
                        };
                        (grab, p.y)
                    })
                }
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    grabbed.map(|grab| (grab, position.y))
                }
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                    if grabbed.is_some() =>
                {
                    tree.state.downcast_mut::<State>().grabbed = None;
                    shell.capture_event();
                    shell.request_redraw();
                    return;
                }
                _ => None,
            };
            if let Some((grab, y)) = target {
                let offset = offset_for(y - grab, bar.y, bar.height, h, m);
                self.scroll_to(tree, layout, renderer, offset);
                let state = tree.state.downcast_mut::<State>();
                state.grabbed = Some(grab);
                state.metrics = Some(Metrics { offset, ..m });
                shell.capture_event();
                shell.request_redraw();
                return;
            }
        }

        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let metrics = self.read(tree, layout, renderer);
        let state = tree.state.downcast_mut::<State>();
        if state.metrics != metrics {
            state.metrics = metrics;
            shell.request_redraw();
        } else if matches!(event, Event::Mouse(mouse::Event::CursorMoved { .. })) && span.is_some()
        {
            // Hervorhebung beim Überfahren.
            shell.request_redraw();
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if state.grabbed.is_some() {
            return mouse::Interaction::Grabbing;
        }
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        let state = tree.state.downcast_ref::<State>();
        let bar = track(layout.bounds());
        let Some((top, h)) = state.metrics.and_then(|m| grip_span(bar.y, bar.height, m)) else {
            return;
        };
        let active = state.grabbed.is_some() || cursor.is_over(bar);
        let width = if active { 8.0 } else { 6.0 };
        let quad = Quad {
            bounds: Rectangle {
                x: bar.x + (WIDTH - width) / 2.0,
                y: top + 2.0,
                width,
                height: (h - 4.0).max(width),
            },
            border: Border {
                radius: (width / 2.0).into(),
                ..Border::default()
            },
            ..Quad::default()
        };
        let color = if active {
            self.colors.active
        } else {
            self.colors.grip
        };
        <Renderer as renderer::Renderer>::with_layer(renderer, *viewport, |renderer| {
            <Renderer as renderer::Renderer>::fill_quad(renderer, quad, Background::Color(color));
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(viewport: f32, content: f32, offset: f32) -> Metrics {
        Metrics {
            viewport,
            content,
            offset,
        }
    }

    #[test]
    fn grip_is_proportional_when_large_enough() {
        assert_eq!(
            grip_span(0.0, 400.0, m(400.0, 800.0, 0.0)),
            Some((0.0, 200.0))
        );
        assert_eq!(
            grip_span(0.0, 400.0, m(400.0, 800.0, 400.0)),
            Some((200.0, 200.0))
        );
        assert_eq!(
            grip_span(0.0, 400.0, m(400.0, 400.0, 0.0)),
            None,
            "nichts zu scrollen"
        );
    }

    #[test]
    fn long_lists_keep_a_grip_of_at_least_24_px() {
        // 100.000 Zeilen à 56 px in 800 px Höhe: Iced käme auf 0,14 px.
        let metrics = m(800.0, 5_600_000.0, 0.0);
        let (top, h) = grip_span(100.0, 800.0, metrics).unwrap();
        assert_eq!((top, h), (100.0, MIN_GRIP));
        let end = m(800.0, 5_600_000.0, 5_599_200.0);
        assert_eq!(
            grip_span(100.0, 800.0, end),
            Some((100.0 + 800.0 - MIN_GRIP, MIN_GRIP))
        );
    }

    #[test]
    fn dragging_maps_the_free_track_onto_the_whole_list() {
        let metrics = m(800.0, 5_600_000.0, 0.0);
        let max = 5_600_000.0 - 800.0;
        assert_eq!(offset_for(100.0, 100.0, 800.0, MIN_GRIP, metrics), 0.0);
        assert_eq!(
            offset_for(100.0 + 776.0, 100.0, 800.0, MIN_GRIP, metrics),
            max
        );
        assert_eq!(
            offset_for(100.0 + 388.0, 100.0, 800.0, MIN_GRIP, metrics),
            max / 2.0
        );
        assert_eq!(
            offset_for(5000.0, 100.0, 800.0, MIN_GRIP, metrics),
            max,
            "begrenzt"
        );
        assert_eq!(
            offset_for(-5.0, 100.0, 800.0, MIN_GRIP, metrics),
            0.0,
            "begrenzt"
        );
    }

    #[test]
    fn a_track_shorter_than_the_minimum_takes_the_whole_track() {
        assert_eq!(
            grip_span(0.0, 20.0, m(20.0, 10_000.0, 0.0)),
            Some((0.0, 20.0))
        );
        assert_eq!(
            offset_for(5.0, 0.0, 20.0, 20.0, m(20.0, 10_000.0, 0.0)),
            0.0
        );
    }
}
