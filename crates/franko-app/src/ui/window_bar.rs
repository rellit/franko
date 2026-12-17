//! Eigene Fensterleiste (ADR 0014): Minimieren, Maximieren und Schließen, Ziehen über leere
//! Flächen, Größe ändern an den Rändern.
//!
//! Die Knöpfe sitzen im Hauptfenster rechts in der Aktionsleiste, in den übrigen Fenstern in
//! einer schlanken Leiste mit Titel ([`bar`]). Unter macOS zeichnet Franko keine Knöpfe: Dort
//! bleiben die Ampelknöpfe des Systems über dem Inhalt ([`SYSTEM_BUTTONS`]).

use iced::advanced::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay};
use iced::widget::{container, mouse_area, row, svg};
use iced::window::Direction;
use iced::{
    Alignment, Background, Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme,
    Vector, mouse, touch,
};

use super::Ui;
use crate::icons::Icon;

pub const MINIMIZE: &str = "Minimieren";
pub const MAXIMIZE: &str = "Maximieren";
pub const RESTORE: &str = "Verkleinern";
pub const CLOSE: &str = "Schließen";

/// Unter macOS bleiben die Ampelknöpfe des Systems.
pub const SYSTEM_BUTTONS: bool = cfg!(target_os = "macos");
/// Platz für die Ampelknöpfe links oben (macOS).
pub const SYSTEM_BUTTONS_WIDTH: f32 = 78.0;
/// Höhe der Leiste in Nebenfenstern.
pub const BAR_HEIGHT: f32 = 36.0;
/// Breite des Randes, an dem man die Größe zieht.
pub const RESIZE_BORDER: f32 = 6.0;

/// Ob ein Fenster zum Nach-vorne-Holen neu geöffnet werden muss: Unter Wayland kann eine App ihr
/// Fenster nicht selbst in den Vordergrund holen (`gain_focus` bewirkt dort nichts); ein neu
/// geöffnetes Fenster bekommt dagegen den Fokus.
pub fn reopen_to_raise() -> bool {
    cfg!(all(unix, not(target_os = "macos")))
        && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        && std::env::var("WINIT_UNIX_BACKEND").map_or(true, |b| b != "x11")
}

/// Fenster-Einstellungen für die eigene Leiste (`system` = Leiste des Systems behalten).
/// Unter macOS bleibt die Titelleiste, wird aber durchsichtig: Die Ampelknöpfe stehen über dem
/// Inhalt, der Titel verschwindet.
pub fn apply(mut settings: iced::window::Settings, system: bool) -> iced::window::Settings {
    if !system {
        #[cfg(target_os = "macos")]
        {
            settings.platform_specific.title_hidden = true;
            settings.platform_specific.titlebar_transparent = true;
            settings.platform_specific.fullsize_content_view = true;
        }
        #[cfg(not(target_os = "macos"))]
        {
            settings.decorations = false;
        }
    }
    settings
}

/// Breite eines Knopfs.
const BUTTON_WIDTH: f32 = 44.0;
/// Größe der Icons in den Knöpfen.
const GLYPH: f32 = 16.0;

/// Eigene Leiste eines Fensters: welches Fenster, ob maximiert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chrome {
    pub window: iced::window::Id,
    pub maximized: bool,
}

/// Breite der drei Knöpfe (0 unter macOS).
pub fn controls_width() -> f32 {
    if SYSTEM_BUTTONS {
        0.0
    } else {
        3.0 * BUTTON_WIDTH
    }
}

/// Was die Leiste vom Fenster will.
#[derive(Debug, Clone, Copy)]
pub enum WindowCmd {
    /// Fenster mit der Maus verschieben (Taste gedrückt auf leerer Fläche).
    Drag,
    Minimize,
    ToggleMaximize,
    Close,
    /// Größe an einem Rand oder einer Ecke ziehen.
    Resize(Direction),
    /// Fenstermenü des Systems (Rechtsklick auf die Leiste).
    Menu,
}

/// Die drei Knöpfe (unter macOS nichts).
pub fn controls<'a, M: Clone + 'a>(
    ui: &Ui<'_>,
    maximized: bool,
    height: f32,
    on: impl Fn(WindowCmd) -> M,
) -> Element<'a, M> {
    if SYSTEM_BUTTONS {
        return iced::widget::space().width(0).into();
    }
    let p = ui.p;
    let glyph = |icon: Icon, color: Color| -> Element<'a, M> {
        svg(icon.handle())
            .width(GLYPH)
            .height(GLYPH)
            .style(move |_, _| svg::Style { color: Some(color) })
            .into()
    };
    let button = |icon: Icon, label: &'static str, cmd: WindowCmd, danger: bool| {
        let (hover_bg, hover_fg) = if danger {
            (p.danger, Color::WHITE)
        } else {
            (p.field, p.text)
        };
        ui.tip(
            ControlButton {
                faces: [glyph(icon, p.text_secondary), glyph(icon, hover_fg)],
                background: hover_bg,
                on_press: on(cmd),
                size: Size::new(BUTTON_WIDTH, height),
            },
            franko_core::i18n::tr(label),
        )
    };
    let (max_icon, max_label) = if maximized {
        (Icon::Copy, RESTORE)
    } else {
        (Icon::Square, MAXIMIZE)
    };
    row![
        button(Icon::Minus, MINIMIZE, WindowCmd::Minimize, false),
        button(max_icon, max_label, WindowCmd::ToggleMaximize, false),
        button(Icon::X, CLOSE, WindowCmd::Close, true),
    ]
    .into()
}

/// Macht eine Fläche zum Griff des Fensters: Ziehen verschiebt, Doppelklick maximiert. Knöpfe
/// und Felder darin behalten ihre Klicks.
pub fn drag_area<'a, M: Clone + 'a>(
    content: impl Into<Element<'a, M>>,
    on: impl Fn(WindowCmd) -> M,
) -> Element<'a, M> {
    mouse_area(content)
        .on_press(on(WindowCmd::Drag))
        .on_double_click(on(WindowCmd::ToggleMaximize))
        .on_right_press(on(WindowCmd::Menu))
        .into()
}

/// Schlanke Leiste mit Titel und Knöpfen für Nebenfenster.
pub fn bar<'a, M: Clone + 'a>(
    ui: &Ui<'_>,
    title: String,
    maximized: bool,
    on: impl Fn(WindowCmd) -> M,
) -> Element<'a, M> {
    let p = ui.p;
    let lead = if SYSTEM_BUTTONS {
        SYSTEM_BUTTONS_WIDTH
    } else {
        ui.gap(3)
    };
    let title = container(
        ui.text(title, ui.t.typography.scale.meta, p.text_secondary)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding([0.0, lead])
    .align_y(Alignment::Center)
    .clip(true);
    let content = row![
        drag_area(title, &on),
        controls(ui, maximized, BAR_HEIGHT, &on)
    ]
    .height(BAR_HEIGHT)
    .align_y(Alignment::Center);
    container(content)
        .width(Length::Fill)
        .style(super::style::fill(p.sidebar))
        .into()
}

/// Knopf mit eigener Hover-Fläche: zeigt beim Überfahren das zweite Gesicht (andere
/// Icon-Farbe), was `button` mit einem SVG darin nicht kann.
struct ControlButton<'a, M> {
    faces: [Element<'a, M>; 2],
    background: Color,
    on_press: M,
    size: Size,
}

impl<'a, M: Clone + 'a> From<ControlButton<'a, M>> for Element<'a, M> {
    fn from(button: ControlButton<'a, M>) -> Self {
        Element::new(button)
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for ControlButton<'_, M> {
    fn children(&self) -> Vec<Tree> {
        self.faces.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.faces);
    }

    fn size(&self) -> Size<Length> {
        Size::new(
            Length::Fixed(self.size.width),
            Length::Fixed(self.size.height),
        )
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        _limits: &layout::Limits,
    ) -> layout::Node {
        let limits = layout::Limits::new(Size::ZERO, self.size);
        let children = self
            .faces
            .iter_mut()
            .zip(&mut tree.children)
            .map(|(face, tree)| {
                let node = face.as_widget_mut().layout(tree, renderer, &limits);
                let s = node.size();
                node.move_to(Point::new(
                    (self.size.width - s.width) / 2.0,
                    (self.size.height - s.height) / 2.0,
                ))
            })
            .collect();
        layout::Node::with_children(self.size, children)
    }

    fn operate(
        &mut self,
        _tree: &mut Tree,
        _layout: Layout<'_>,
        _renderer: &Renderer,
        _operation: &mut dyn Operation,
    ) {
    }

    fn update(
        &mut self,
        _tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if cursor.is_over(layout.bounds()) =>
            {
                shell.publish(self.on_press.clone());
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                shell.request_redraw();
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        mouse::Interaction::None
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
        let hovered = cursor.is_over(layout.bounds());
        if hovered {
            <Renderer as renderer::Renderer>::fill_quad(
                renderer,
                Quad {
                    bounds: layout.bounds(),
                    ..Quad::default()
                },
                Background::Color(self.background),
            );
        }
        let i = usize::from(hovered);
        if let Some(face_layout) = layout.children().nth(i) {
            self.faces[i].as_widget().draw(
                &tree.children[i],
                renderer,
                theme,
                style,
                face_layout,
                cursor,
                viewport,
            );
        }
    }

    fn overlay<'b>(
        &'b mut self,
        _tree: &'b mut Tree,
        _layout: Layout<'b>,
        _renderer: &Renderer,
        _viewport: &Rectangle,
        _translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        None
    }
}

/// Rand eines Fensters, an dem die Größe gezogen wird (`None` innen).
pub fn edge(bounds: Rectangle, at: Point, border: f32) -> Option<Direction> {
    if !bounds.contains(at) {
        return None;
    }
    // Ecken etwas großzügiger, damit man sie trifft.
    let corner = border * 2.0;
    let left = at.x - bounds.x;
    let right = bounds.x + bounds.width - at.x;
    let top = at.y - bounds.y;
    let bottom = bounds.y + bounds.height - at.y;
    let near = |d: f32, w: f32| d <= w;
    Some(match () {
        () if near(top, corner) && near(left, corner) => Direction::NorthWest,
        () if near(top, corner) && near(right, corner) => Direction::NorthEast,
        () if near(bottom, corner) && near(left, corner) => Direction::SouthWest,
        () if near(bottom, corner) && near(right, corner) => Direction::SouthEast,
        () if near(top, border) => Direction::North,
        () if near(bottom, border) => Direction::South,
        () if near(left, border) => Direction::West,
        () if near(right, border) => Direction::East,
        () => return None,
    })
}

fn cursor_for(direction: Direction) -> mouse::Interaction {
    match direction {
        Direction::North | Direction::South => mouse::Interaction::ResizingVertically,
        Direction::East | Direction::West => mouse::Interaction::ResizingHorizontally,
        Direction::NorthWest | Direction::SouthEast => mouse::Interaction::ResizingDiagonallyDown,
        Direction::NorthEast | Direction::SouthWest => mouse::Interaction::ResizingDiagonallyUp,
    }
}

/// Legt Rahmen und Ränder zum Größeziehen um den Inhalt eines Fensters. `frame` ist die Farbe
/// des 1-px-Rahmens, der das Fenster von dem darunter abgrenzt; `None`, wenn das Fenster
/// maximiert ist oder das System Leiste und Rahmen zeichnet – dann gibt es auch keine Ränder.
pub fn resize_edges<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    frame: Option<Color>,
    on: impl Fn(Direction) -> M + 'a,
) -> Element<'a, M> {
    Element::new(ResizeEdges {
        content: content.into(),
        enabled: frame.is_some(),
        frame,
        on: Box::new(on),
    })
}

/// Breite des Fensterrahmens.
pub const FRAME_WIDTH: f32 = 1.0;

struct ResizeEdges<'a, M> {
    content: Element<'a, M>,
    enabled: bool,
    frame: Option<Color>,
    on: Box<dyn Fn(Direction) -> M + 'a>,
}

impl<M> Widget<M, Theme, Renderer> for ResizeEdges<'_, M> {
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
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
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
        if self.enabled
            && let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event
            && let Some(at) = cursor.position()
            && let Some(direction) = edge(layout.bounds(), at, RESIZE_BORDER)
        {
            shell.publish((self.on)(direction));
            shell.capture_event();
            return;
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
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.enabled
            && let Some(at) = cursor.position()
            && let Some(direction) = edge(layout.bounds(), at, RESIZE_BORDER)
        {
            return cursor_for(direction);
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
        if let Some(color) = self.frame {
            // Eigene Ebene, damit der Rahmen auch über Bildlaufbereichen am Rand liegt.
            let bounds = layout.bounds();
            renderer.with_layer(bounds, |renderer| {
                renderer.fill_quad(
                    Quad {
                        bounds,
                        border: iced::Border {
                            color,
                            width: FRAME_WIDTH,
                            radius: 0.0.into(),
                        },
                        ..Quad::default()
                    },
                    Background::Color(Color::TRANSPARENT),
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

    const WINDOW: Rectangle = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 800.0,
        height: 600.0,
    };

    fn at(x: f32, y: f32) -> Option<&'static str> {
        edge(WINDOW, Point::new(x, y), RESIZE_BORDER).map(|d| match d {
            Direction::North => "N",
            Direction::South => "S",
            Direction::East => "E",
            Direction::West => "W",
            Direction::NorthEast => "NE",
            Direction::NorthWest => "NW",
            Direction::SouthEast => "SE",
            Direction::SouthWest => "SW",
        })
    }

    #[test]
    fn edges_and_corners() {
        assert_eq!(at(400.0, 2.0), Some("N"));
        assert_eq!(at(400.0, 597.0), Some("S"));
        assert_eq!(at(1.0, 300.0), Some("W"));
        assert_eq!(at(799.0, 300.0), Some("E"));
        assert_eq!(at(10.0, 3.0), Some("NW"), "Ecke großzügiger");
        assert_eq!(at(795.0, 590.0), Some("SE"));
        assert_eq!(at(790.0, 2.0), Some("NE"));
        assert_eq!(at(2.0, 595.0), Some("SW"));
    }

    #[test]
    fn inside_and_outside_is_no_edge() {
        assert_eq!(at(400.0, 300.0), None);
        assert_eq!(at(7.0, 300.0), None);
        assert_eq!(at(-1.0, 300.0), None);
    }
}
