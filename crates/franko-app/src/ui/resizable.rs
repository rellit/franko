//! Verbreiterbare Bereiche (Ordnerleiste, Liste): Die Trennlinie rechts daneben lässt sich mit der
//! Maus ziehen; Franko merkt sich die Breite (Konzept, Abschnitt Layout).
//!
//! Der Griff liegt auf der Linie und ein paar Pixel links und rechts davon. Er prüft Ereignisse,
//! bevor der Bereich sie bekommt, und fängt sie ab: Ein Druck dort wählt keinen Ordner, keine
//! Zeile und beginnt kein Drag & Drop.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget, overlay};
use iced::{
    Background, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, mouse,
};

/// Greifbare Breite links der Linie (im Bereich selbst).
const GRIP_INSIDE: f32 = 3.0;
/// Greifbare Breite ab der Linie nach rechts (Linie und Nachbar).
const GRIP_OUTSIDE: f32 = 5.0;

/// Kleinste Breite der Ordnerleiste.
pub const FOLDERS_MIN: f32 = 180.0;
/// Größte Breite der Ordnerleiste.
pub const FOLDERS_MAX: f32 = 480.0;
/// Kleinste Breite der Liste.
pub const LIST_MIN: f32 = 280.0;
/// Platz, der rechts der Liste mindestens für die Vorschau bleibt.
pub const PREVIEW_MIN: f32 = 320.0;

/// Welche Trennlinie gezogen wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaneEdge {
    /// Zwischen Ordnerleiste und Liste.
    Folders,
    /// Zwischen Liste und Vorschau.
    List,
}

/// Breiten von Ordnerleiste und Liste: gespeichert oder Vorgabe, in den Grenzen und so, dass rechts
/// Platz für die Vorschau bleibt (soweit das Fenster reicht).
pub fn widths(
    window: f32,
    folders: Option<u32>,
    list: Option<u32>,
    defaults: (f32, f32),
) -> (f32, f32) {
    let folders = folders
        .map_or(defaults.0, |w| w as f32)
        .clamp(FOLDERS_MIN, FOLDERS_MAX);
    let room = (window - folders - 2.0 - PREVIEW_MIN).max(LIST_MIN);
    let list = list.map_or(defaults.1, |w| w as f32).clamp(LIST_MIN, room);
    (folders, list)
}

/// Ein Bereich mit fester Breite und ziehbarer Kante rechts.
pub struct Resizable<'a, Message> {
    content: Element<'a, Message>,
    width: f32,
    on_resize: Box<dyn Fn(f32) -> Message + 'a>,
    on_done: Message,
    /// Farbe der Linie beim Überfahren und Ziehen.
    highlight: Color,
}

impl<'a, Message: Clone + 'a> Resizable<'a, Message> {
    pub fn new(
        content: impl Into<Element<'a, Message>>,
        width: f32,
        on_resize: impl Fn(f32) -> Message + 'a,
        on_done: Message,
        highlight: Color,
    ) -> Self {
        Self {
            content: content.into(),
            width,
            on_resize: Box::new(on_resize),
            on_done,
            highlight,
        }
    }
}

#[derive(Debug, Default)]
struct State {
    /// Beim Drücken: Zeigerposition und Breite.
    drag: Option<(f32, f32)>,
    hover: bool,
}

/// Greifbare Fläche um die rechte Kante.
fn grip(bounds: Rectangle) -> Rectangle {
    Rectangle {
        x: bounds.x + bounds.width - GRIP_INSIDE,
        y: bounds.y,
        width: GRIP_INSIDE + GRIP_OUTSIDE,
        height: bounds.height,
    }
}

impl<'a, Message: Clone + 'a> Widget<Message, Theme, Renderer> for Resizable<'a, Message> {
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
        Size::new(Length::Fixed(self.width), Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let max = limits.max();
        let size = Size::new(self.width.min(max.width), max.height);
        let child = self.content.as_widget_mut().layout(
            &mut tree.children[0],
            renderer,
            &layout::Limits::new(Size::ZERO, size),
        );
        layout::Node::with_children(size, vec![child])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(child) = layout.children().next() {
            self.content
                .as_widget_mut()
                .operate(&mut tree.children[0], child, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let grip = grip(layout.bounds());
        let state = tree.state.downcast_mut::<State>();
        let on_grip = cursor.is_over(grip);
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if on_grip && !shell.is_event_captured() =>
            {
                if let Some(at) = cursor.position() {
                    state.drag = Some((at.x, self.width));
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some((x, width)) = state.drag {
                    shell.publish((self.on_resize)(width + position.x - x));
                    shell.capture_event();
                } else if on_grip != state.hover {
                    state.hover = on_grip;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.drag.is_some() =>
            {
                state.drag = None;
                state.hover = on_grip;
                shell.publish(self.on_done.clone());
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorLeft) => state.hover = false,
            _ => {}
        }
        if state.drag.is_some() && matches!(event, Event::Mouse(_)) {
            return;
        }
        // Auf dem Griff ist der Zeiger für den Bereich nicht da (kein Überfahren, kein Ziel).
        let inner = if on_grip {
            mouse::Cursor::Unavailable
        } else {
            cursor
        };
        if let Some(child) = layout.children().next() {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                child,
                inner,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
        // Der Nachbar rechts soll den Zeiger auf dem Griff auch nicht sehen.
        if on_grip && matches!(event, Event::Mouse(_)) {
            shell.capture_event();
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
        if state.drag.is_some() || cursor.is_over(grip(layout.bounds())) {
            return mouse::Interaction::ResizingHorizontally;
        }
        layout
            .children()
            .next()
            .map_or_else(Default::default, |child| {
                self.content.as_widget().mouse_interaction(
                    &tree.children[0],
                    child,
                    cursor,
                    viewport,
                    renderer,
                )
            })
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
        if let Some(child) = layout.children().next() {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child,
                cursor,
                viewport,
            );
        }
        let state = tree.state.downcast_ref::<State>();
        if state.drag.is_some() || state.hover {
            // Über der Linie (die als Nachbar danach gezeichnet wird): eigene Ebene.
            let bounds = layout.bounds();
            let line = Rectangle {
                x: bounds.x + bounds.width - 1.0,
                y: bounds.y,
                width: 3.0,
                height: bounds.height,
            };
            renderer.with_layer(line, |renderer| {
                renderer.fill_quad(
                    Quad {
                        bounds: line,
                        ..Quad::default()
                    },
                    Background::Color(self.highlight),
                );
            });
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let child = layout.children().next()?;
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            child,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: Clone + 'a> From<Resizable<'a, Message>> for Element<'a, Message> {
    fn from(r: Resizable<'a, Message>) -> Self {
        Element::new(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULTS: (f32, f32) = (248.0, 400.0);

    #[test]
    fn defaults_without_stored_widths() {
        assert_eq!(widths(1440.0, None, None, DEFAULTS), DEFAULTS);
    }

    #[test]
    fn stored_widths_within_limits() {
        assert_eq!(
            widths(1440.0, Some(300), Some(500), DEFAULTS),
            (300.0, 500.0)
        );
        assert_eq!(
            widths(1440.0, Some(20), Some(10), DEFAULTS),
            (FOLDERS_MIN, LIST_MIN)
        );
        assert_eq!(widths(1440.0, Some(2000), None, DEFAULTS).0, FOLDERS_MAX);
    }

    #[test]
    fn the_preview_keeps_room() {
        // 1000 − 248 − 2 − 320 = 430 für die Liste.
        assert_eq!(widths(1000.0, None, Some(900), DEFAULTS), (248.0, 430.0));
        // Zu schmales Fenster: die Liste behält ihr Minimum.
        assert_eq!(widths(600.0, None, Some(900), DEFAULTS), (248.0, LIST_MIN));
    }

    #[test]
    fn grip_covers_the_edge_and_a_little_beyond() {
        let g = grip(Rectangle::new(
            iced::Point::new(0.0, 10.0),
            Size::new(248.0, 500.0),
        ));
        assert_eq!((g.x, g.width, g.y, g.height), (245.0, 8.0, 10.0, 500.0));
    }
}
