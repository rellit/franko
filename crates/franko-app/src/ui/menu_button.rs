//! Menüs über allem anderen: der unauffällige Knopf mit aufklappbarem Menü (das „…“ im Kopf einer
//! Mail) und Kontextmenüs (Rechtsklick auf Zeile, Ordner, Konto, falsch geschriebenes Wort).
//!
//! Iced hat dafür kein Widget: `pick_list` zeigt nur Text in seiner eigenen Breite. Hier ist das
//! Menü ein beliebiges Element (dieselbe Karte wie die übrigen Menüs) in einer Ebene über dem
//! ganzen Fenster. Ob es offen ist, bestimmt die App. Solange es offen ist, gehören alle Klicks
//! dieser Ebene: Ein Klick daneben schließt das Menü und wirkt sonst nirgends (er wird
//! verschluckt), Esc schließt es in der App.
//!
//! Ein offenes Menü lässt sich mit den Tasten bedienen: ↑/↓, Pos1/Ende und Tab wählen einen
//! Eintrag, Enter oder Leertaste führt ihn aus. Dafür steht ein gedachter Zeiger auf dem Eintrag;
//! Knöpfe zeichnen sich dadurch wie überfahren und reagieren wie auf einen Klick. So funktioniert
//! es mit jeder Menükarte, ohne dass die Einträge davon wissen.

use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{Id, Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell};
use iced::keyboard::{self, Key, key::Named};
use iced::{
    Background, Border, Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme,
    Vector, mouse, touch,
};

/// Mit den Tasten gewählter Eintrag des offenen Menüs.
#[derive(Debug, Default)]
struct Chosen(Option<usize>);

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
    placement: Placement,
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
            placement: Placement::BelowRight,
        }
    }

    /// Breite des Menüs.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Menü linksbündig unter dem Knopf statt rechtsbündig.
    pub fn left(mut self) -> Self {
        self.placement = Placement::BelowLeft;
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
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Chosen>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Chosen::default())
    }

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
                // Offen fängt die Menü-Ebene alle Klicks ab (auch den auf den Knopf).
                if cursor.is_over(layout.bounds()) {
                    shell.publish((self.on_toggle)(!self.open));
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
        let chosen = tree.state.downcast_mut::<Chosen>();
        if !self.open {
            chosen.0 = None;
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
            chosen: &mut chosen.0,
            anchor: layout.bounds() + translation,
            width: self.width,
            gap: self.gap,
            placement: self.placement,
            on_close: (self.on_toggle)(false),
        })))
    }
}

impl<'a, Message: Clone + 'a> From<MenuButton<'a, Message>> for Element<'a, Message> {
    fn from(button: MenuButton<'a, Message>) -> Self {
        Element::new(button)
    }
}

/// Wo ein Menü erscheint.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Placement {
    /// Rechtsbündig unter dem Knopf.
    BelowRight,
    /// Linksbündig unter dem Element.
    BelowLeft,
    /// An einem Punkt, gemessen von der linken oberen Ecke des Elements.
    At(Point),
}

/// Ein Element mit Kontextmenü: Es selbst bleibt, wie es ist; offen liegt das Menü in einer
/// Ebene darüber (linksbündig darunter oder an einem Punkt). Jeder Klick außerhalb des Menüs
/// meldet `on_close` und wird verschluckt.
pub struct ContextMenu<'a, Message> {
    /// Element und Menü.
    items: [Element<'a, Message>; 2],
    open: bool,
    on_close: Message,
    width: f32,
    gap: f32,
    placement: Placement,
}

impl<'a, Message: Clone + 'a> ContextMenu<'a, Message> {
    pub fn new(
        content: impl Into<Element<'a, Message>>,
        menu: impl Into<Element<'a, Message>>,
        open: bool,
        on_close: Message,
    ) -> Self {
        Self {
            items: [content.into(), menu.into()],
            open,
            on_close,
            width: 240.0,
            gap: 2.0,
            placement: Placement::BelowLeft,
        }
    }

    /// Breite des Menüs.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Menü an diesem Punkt (von der linken oberen Ecke des Elements aus) statt darunter.
    pub fn at(mut self, point: Point) -> Self {
        self.placement = Placement::At(point);
        self
    }
}

impl<'a, Message: Clone + 'a> Widget<Message, Theme, Renderer> for ContextMenu<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Chosen>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Chosen::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.items.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.items);
    }

    fn size(&self) -> Size<Length> {
        self.items[0].as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.items[0].as_widget().size_hint()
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
        self.items[0]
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
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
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
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.items[0].as_widget().mouse_interaction(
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
        let [content, menu] = &mut self.items;
        let (content_tree, menu_tree) = tree.children.split_at_mut(1);
        let chosen = tree.state.downcast_mut::<Chosen>();
        if !self.open {
            chosen.0 = None;
            return content.as_widget_mut().overlay(
                &mut content_tree[0],
                layout,
                renderer,
                viewport,
                translation,
            );
        }
        Some(overlay::Element::new(Box::new(Menu {
            menu,
            tree: &mut menu_tree[0],
            chosen: &mut chosen.0,
            anchor: layout.bounds() + translation,
            width: self.width,
            gap: self.gap,
            placement: self.placement,
            on_close: self.on_close.clone(),
        })))
    }
}

impl<'a, Message: Clone + 'a> From<ContextMenu<'a, Message>> for Element<'a, Message> {
    fn from(menu: ContextMenu<'a, Message>) -> Self {
        Element::new(menu)
    }
}

/// Das aufgeklappte Menü: eine Ebene über dem ganzen Fenster, das Menü darin.
struct Menu<'a, 'b, Message> {
    menu: &'a mut Element<'b, Message>,
    tree: &'a mut Tree,
    chosen: &'a mut Option<usize>,
    /// Grenzen des Knopfs bzw. Elements im Fenster.
    anchor: Rectangle,
    width: f32,
    gap: f32,
    placement: Placement,
    /// Klick neben das Menü.
    on_close: Message,
}

impl<Message> Menu<'_, '_, Message> {
    /// Mitte jedes Eintrags, der sich ausführen lässt (ausgegraute und Trennlinien nicht).
    fn entries(&self, menu: Layout<'_>, renderer: &Renderer) -> Vec<Point> {
        let Some(column) = menu.children().next() else {
            return Vec::new();
        };
        let bounds = menu.bounds();
        column
            .children()
            .map(|entry| entry.bounds().center())
            .filter(|at| {
                self.menu.as_widget().mouse_interaction(
                    self.tree,
                    menu,
                    mouse::Cursor::Available(*at),
                    &bounds,
                    renderer,
                ) == mouse::Interaction::Pointer
            })
            .collect()
    }

    /// Der Zeiger für das Menü: auf dem mit den Tasten gewählten Eintrag, sonst der echte.
    fn cursor(&self, menu: Layout<'_>, renderer: &Renderer, real: mouse::Cursor) -> mouse::Cursor {
        self.chosen
            .and_then(|i| self.entries(menu, renderer).get(i).copied())
            .map_or(real, mouse::Cursor::Available)
    }
}

/// Nächster Eintrag zu einer Taste (im Kreis); `None`: Die Taste wählt nichts.
fn choose(key: &Key, shift: bool, chosen: Option<usize>, count: usize) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let down = chosen.map_or(0, |i| if i >= last { 0 } else { i + 1 });
    let up = chosen.map_or(last, |i| if i == 0 { last } else { (i - 1).min(last) });
    match key.as_ref() {
        Key::Named(Named::ArrowDown) => Some(down),
        Key::Named(Named::ArrowUp) => Some(up),
        Key::Named(Named::Tab) => Some(if shift { up } else { down }),
        Key::Named(Named::Home) => Some(0),
        Key::Named(Named::End) => Some(last),
        _ => None,
    }
}

impl<Message: Clone> overlay::Overlay<Message, Theme, Renderer> for Menu<'_, '_, Message> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let limits =
            layout::Limits::new(Size::ZERO, Size::new(self.width, bounds.height)).width(self.width);
        let node = self
            .menu
            .as_widget_mut()
            .layout(self.tree, renderer, &limits);
        let size = node.size();
        let at = match self.placement {
            Placement::BelowRight => place(self.anchor, size, bounds, self.gap),
            Placement::BelowLeft => place_left(self.anchor, size, bounds, self.gap),
            Placement::At(p) => clamp(
                Point::new(self.anchor.x + p.x, self.anchor.y + p.y),
                size,
                bounds,
            ),
        };
        layout::Node::with_children(bounds, vec![node.move_to(at)])
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        let Some(menu) = layout.children().next() else {
            return;
        };
        let cursor = self.cursor(menu, renderer, cursor);
        self.menu.as_widget().draw(
            self.tree,
            renderer,
            theme,
            style,
            menu,
            cursor,
            &menu.bounds(),
        );
    }

    fn operate(&mut self, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        if let Some(menu) = layout.children().next() {
            self.menu
                .as_widget_mut()
                .operate(self.tree, menu, renderer, operation);
        }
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
        let Some(menu) = layout.children().next() else {
            return;
        };
        let bounds = menu.bounds();
        if let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event {
            let entries = self.entries(menu, renderer);
            if let Some(next) = choose(key, modifiers.shift(), *self.chosen, entries.len()) {
                *self.chosen = Some(next);
                shell.request_redraw();
                shell.capture_event();
                return;
            }
            if matches!(key.as_ref(), Key::Named(Named::Enter | Named::Space)) {
                // Ein Klick auf den gewählten Eintrag; ohne Wahl geschieht nichts.
                if let Some(at) = self.chosen.and_then(|i| entries.get(i).copied()) {
                    for click in [
                        mouse::Event::ButtonPressed(mouse::Button::Left),
                        mouse::Event::ButtonReleased(mouse::Button::Left),
                    ] {
                        // Je Hälfte eine eigene Shell: Knöpfe übergehen verbrauchte Ereignisse.
                        let mut messages = Vec::new();
                        let mut half = Shell::new(&mut messages);
                        self.menu.as_widget_mut().update(
                            self.tree,
                            &Event::Mouse(click),
                            menu,
                            mouse::Cursor::Available(at),
                            renderer,
                            clipboard,
                            &mut half,
                            &bounds,
                        );
                        shell.merge(half, std::convert::identity);
                    }
                }
                shell.capture_event();
                return;
            }
        }
        // Wer die Maus bewegt, wählt wieder mit ihr.
        if matches!(event, Event::Mouse(_) | Event::Touch(_)) && self.chosen.take().is_some() {
            shell.request_redraw();
        }
        let shown = self.cursor(menu, renderer, cursor);
        self.menu.as_widget_mut().update(
            self.tree, event, menu, shown, renderer, clipboard, shell, &bounds,
        );
        match event {
            // Daneben gedrückt (welche Taste auch immer): schließen und verschlucken.
            Event::Mouse(mouse::Event::ButtonPressed(_))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if !cursor.is_over(bounds) =>
            {
                shell.publish(self.on_close.clone());
                shell.capture_event();
            }
            // Alles andere mit Maus oder Finger bleibt in dieser Ebene, solange das Menü offen ist.
            Event::Mouse(_) | Event::Touch(_) => shell.capture_event(),
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let Some(menu) = layout.children().next() else {
            return mouse::Interaction::Idle;
        };
        if !cursor.is_over(menu.bounds()) {
            // Nicht `None`: Darunter reagiert nichts auf den Zeiger, solange das Menü offen ist.
            return mouse::Interaction::Idle;
        }
        match self.menu.as_widget().mouse_interaction(
            self.tree,
            menu,
            cursor,
            &menu.bounds(),
            renderer,
        ) {
            mouse::Interaction::None => mouse::Interaction::Idle,
            other => other,
        }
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

/// Linksbündig unter dem Element; reicht der Platz unten nicht, darüber.
pub fn place_left(anchor: Rectangle, size: Size, window: Size, gap: f32) -> Point {
    let below = anchor.y + anchor.height + gap;
    let y = if below + size.height <= window.height {
        below
    } else {
        anchor.y - gap - size.height
    };
    clamp(Point::new(anchor.x, y), size, window)
}

/// Ganz im Fenster.
fn clamp(at: Point, size: Size, window: Size) -> Point {
    Point::new(
        at.x.clamp(0.0, (window.width - size.width).max(0.0)),
        at.y.clamp(0.0, (window.height - size.height).max(0.0)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_menu_left_below_or_above_and_inside_the_window() {
        let anchor = Rectangle::new(Point::new(10.0, 100.0), Size::new(200.0, 30.0));
        assert_eq!(
            place_left(anchor, Size::new(240.0, 150.0), WINDOW, 2.0),
            Point::new(10.0, 132.0)
        );
        let low = Rectangle::new(Point::new(700.0, 500.0), Size::new(200.0, 30.0));
        assert_eq!(
            place_left(low, Size::new(240.0, 150.0), WINDOW, 2.0),
            Point::new(560.0, 348.0)
        );
        assert_eq!(
            clamp(Point::new(-5.0, 590.0), Size::new(100.0, 50.0), WINDOW),
            Point::new(0.0, 550.0)
        );
    }

    #[test]
    fn keys_walk_the_entries_in_a_circle() {
        let key = Key::Named;
        assert_eq!(choose(&key(Named::ArrowDown), false, None, 3), Some(0));
        assert_eq!(choose(&key(Named::ArrowUp), false, None, 3), Some(2));
        assert_eq!(choose(&key(Named::ArrowDown), false, Some(2), 3), Some(0));
        assert_eq!(choose(&key(Named::ArrowUp), false, Some(0), 3), Some(2));
        assert_eq!(choose(&key(Named::Tab), true, Some(2), 3), Some(1));
        assert_eq!(choose(&key(Named::Home), false, Some(2), 3), Some(0));
        assert_eq!(choose(&key(Named::End), false, None, 3), Some(2));
        // Weniger Einträge als vorher, gar keine, andere Tasten.
        assert_eq!(choose(&key(Named::ArrowUp), false, Some(9), 3), Some(2));
        assert_eq!(choose(&key(Named::ArrowDown), false, None, 0), None);
        assert_eq!(choose(&key(Named::Escape), false, Some(1), 3), None);
    }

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
