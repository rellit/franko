//! Unauffälliger Knopf, der ein Menü unter sich aufklappt (das „…“ im Kopf einer Mail).
//!
//! Iced hat dafür kein Widget: `pick_list` zeigt nur Text in seiner eigenen Breite. Hier ist das
//! Menü ein beliebiges Element (dieselbe Karte wie die übrigen Menüs), rechtsbündig unter dem
//! Knopf bzw. darüber, wenn unten kein Platz ist. Ob es offen ist, bestimmt die App, wie bei den
//! anderen Menüs: ein Klick auf den Knopf oder daneben meldet `on_toggle`, Esc schließt es dort.

use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{Id, Operation, Tree, Widget};
use iced::advanced::{Clipboard, Shell};
use iced::{
    Background, Border, Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme,
    Vector, mouse, touch,
};

/// Knopf mit aufklappbarem Menü.
pub struct MenuButton<'a, Message> {
    /// Knopf und Menü.
    items: [Element<'a, Message>; 2],
    open: bool,
    on_toggle: Box<dyn Fn(bool) -> Message + 'a>,
    width: f32,
    gap: f32,
    /// Hintergrund beim Überfahren und bei offenem Menü, mit Eckenradius.
    hover: Option<(Color, f32)>,
    id: Option<Id>,
}

impl<'a, Message: Clone + 'a> MenuButton<'a, Message> {
    pub fn new(
        face: impl Into<Element<'a, Message>>,
        menu: impl Into<Element<'a, Message>>,
        open: bool,
        on_toggle: impl Fn(bool) -> Message + 'a,
    ) -> Self {
        Self {
            items: [face.into(), menu.into()],
            open,
            on_toggle: Box::new(on_toggle),
            width: 240.0,
            gap: 4.0,
            hover: None,
            id: None,
        }
    }

    /// Breite des Menüs.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Hintergrund beim Überfahren und bei offenem Menü.
    pub fn hover(mut self, color: Color, radius: f32) -> Self {
        self.hover = Some((color, radius));
        self
    }

    /// Id des Knopfs (Tests finden ihn darüber).
    pub fn id(mut self, id: impl Into<Id>) -> Self {
        self.id = Some(id.into());
        self
    }
}

impl<'a, Message: Clone + 'a> Widget<Message, Theme, Renderer> for MenuButton<'a, Message> {
    fn children(&self) -> Vec<Tree> {
        self.items.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.items);
    }

    fn size(&self) -> Size<Length> {
        self.items[0].as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.items[0]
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
        operation.container(self.id.as_ref(), layout.bounds());
        operation.traverse(&mut |operation| {
            self.items[0].as_widget_mut().operate(
                &mut tree.children[0],
                layout,
                renderer,
                operation,
            );
        });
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
        // Der Knopf selbst (z. B. ein Tooltip) bekommt die Ereignisse zuerst.
        self.items[0].as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                if cursor.is_over(layout.bounds()) {
                    shell.publish((self.on_toggle)(!self.open));
                    shell.capture_event();
                } else if self.open {
                    // Das Menü hat den Klick nicht genommen: er ging daneben.
                    shell.publish((self.on_toggle)(false));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if self.hover.is_some() => {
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
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            self.items[0].as_widget().mouse_interaction(
                &tree.children[0],
                layout,
                cursor,
                viewport,
                renderer,
            )
        }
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
        if let Some((color, radius)) = self.hover
            && (self.open || cursor.is_over(layout.bounds()))
        {
            <Renderer as renderer::Renderer>::fill_quad(
                renderer,
                Quad {
                    bounds: layout.bounds(),
                    border: Border {
                        radius: radius.into(),
                        ..Border::default()
                    },
                    ..Quad::default()
                },
                Background::Color(color),
            );
        }
        self.items[0].as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let [face, menu] = &mut self.items;
        let (face_tree, menu_tree) = tree.children.split_at_mut(1);
        if !self.open {
            return face.as_widget_mut().overlay(
                &mut face_tree[0],
                layout,
                renderer,
                viewport,
                translation,
            );
        }
        Some(overlay::Element::new(Box::new(Menu {
            menu,
            tree: &mut menu_tree[0],
            anchor: layout.bounds() + translation,
            width: self.width,
            gap: self.gap,
        })))
    }
}

impl<'a, Message: Clone + 'a> From<MenuButton<'a, Message>> for Element<'a, Message> {
    fn from(button: MenuButton<'a, Message>) -> Self {
        Element::new(button)
    }
}

/// Das aufgeklappte Menü.
struct Menu<'a, 'b, Message> {
    menu: &'a mut Element<'b, Message>,
    tree: &'a mut Tree,
    /// Grenzen des Knopfs im Fenster.
    anchor: Rectangle,
    width: f32,
    gap: f32,
}

impl<Message> overlay::Overlay<Message, Theme, Renderer> for Menu<'_, '_, Message> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let limits =
            layout::Limits::new(Size::ZERO, Size::new(self.width, bounds.height)).width(self.width);
        let node = self
            .menu
            .as_widget_mut()
            .layout(self.tree, renderer, &limits);
        let size = node.size();
        node.move_to(place(self.anchor, size, bounds, self.gap))
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        self.menu.as_widget().draw(
            self.tree,
            renderer,
            theme,
            style,
            layout,
            cursor,
            &layout.bounds(),
        );
    }

    fn operate(&mut self, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.menu
            .as_widget_mut()
            .operate(self.tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        let bounds = layout.bounds();
        self.menu.as_widget_mut().update(
            self.tree, event, layout, cursor, renderer, clipboard, shell, &bounds,
        );
        // Klicks ins Menü (auch auf den Rand) schließen es nicht.
        if cursor.is_over(bounds) && matches!(event, Event::Mouse(_) | Event::Touch(_)) {
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if !cursor.is_over(layout.bounds()) {
            return mouse::Interaction::None;
        }
        self.menu.as_widget().mouse_interaction(
            self.tree,
            layout,
            cursor,
            &layout.bounds(),
            renderer,
        )
    }
}

/// Lage des Menüs: rechtsbündig unter dem Knopf; reicht der Platz unten nicht, darüber. Nie
/// über den Fensterrand hinaus.
pub fn place(anchor: Rectangle, size: Size, window: Size, gap: f32) -> Point {
    let x = (anchor.x + anchor.width - size.width).clamp(0.0, (window.width - size.width).max(0.0));
    let below = anchor.y + anchor.height + gap;
    let y = if below + size.height <= window.height {
        below
    } else {
        (anchor.y - gap - size.height).max(0.0)
    };
    Point::new(x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Size = Size::new(800.0, 600.0);

    #[test]
    fn right_aligned_below_the_button() {
        let anchor = Rectangle::new(Point::new(700.0, 20.0), Size::new(28.0, 28.0));
        let p = place(anchor, Size::new(240.0, 150.0), WINDOW, 4.0);
        assert_eq!(p, Point::new(488.0, 52.0));
    }

    #[test]
    fn above_when_there_is_no_room_below() {
        let anchor = Rectangle::new(Point::new(700.0, 540.0), Size::new(28.0, 28.0));
        let p = place(anchor, Size::new(240.0, 150.0), WINDOW, 4.0);
        assert_eq!(p, Point::new(488.0, 386.0));
    }

    #[test]
    fn never_past_the_left_edge() {
        let anchor = Rectangle::new(Point::new(10.0, 20.0), Size::new(28.0, 28.0));
        let p = place(anchor, Size::new(240.0, 150.0), WINDOW, 4.0);
        assert_eq!(p.x, 0.0);
    }
}
