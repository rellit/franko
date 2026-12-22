//! HTML-Mail als Kacheln (M05): Das Widget zeigt die Bilder, die der Render-Thread geliefert hat,
//! und meldet, was es braucht – seine Breite (für das Layout), die sichtbaren Kacheln, den
//! Mauszeiger über dem Dokument (für das Linkziel in der Statuszeile), Klicks und Gesten der
//! Textauswahl (B11: ziehen, Doppel-/Dreifachklick, Umschalt+Klick, Strg+C, Strg+A, Rechtsklick).
//! Die Auswahl selbst lebt im Dokument des Render-Threads; die Kacheln zeigen sie.
//!
//! Ist das Dokument breiter als die Anzeige (es ragt über den Rand oder zerfällt schmal und ist
//! deshalb breiter gelayoutet), scrollt die Anzeige selbst waagerecht: eine Leiste am unteren Rand
//! des sichtbaren Teils (Griff ziehen oder in die Leiste klicken), Umschalt+Mausrad und
//! waagerechtes Wischen auf dem Touchpad. Gemeldete Punkte sind Punkte im Dokument.
//!
//! Fehlende Kacheln bleiben weiß, bis sie da sind.

use std::collections::BTreeMap;

use franko_html::{Select, TILE_HEIGHT};
use iced::advanced::image::{self as advanced_image, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::mouse;
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell};
use iced::widget::image::Handle;
use iced::{
    Background, Border, Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme,
    keyboard, window,
};

use super::scroll_grip::{self, Colors, Metrics};

/// Zeiger muss sich so weit bewegen, bevor eine neue Linkabfrage rausgeht.
const POINTER_STEP: f32 = 3.0;
/// Beim Markieren: so weit, bevor die Auswahl neu erweitert wird.
const SELECT_STEP: f32 = 2.0;
/// Höhe der waagerechten Leiste (so hoch wie die senkrechte breit ist).
pub const BAR: f32 = scroll_grip::WIDTH;
/// Pixel je Zeile des Mausrads (wie bei Iced).
const LINE: f32 = 60.0;

/// Was die Anzeige zur Textauswahl meldet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pick {
    Select(Select),
    /// Maustaste losgelassen: Auswahl fertig.
    Done,
    /// Strg+C auf eine Auswahl.
    Copy,
    /// Rechtsklick auf eine Auswahl (Stelle im Widget).
    Menu(Point),
}

pub struct HtmlView<'a, Message> {
    /// Höhe des Dokuments (logische Pixel).
    height: f32,
    /// Breite des Dokuments und seiner Kacheln; breiter als die Anzeige: sie scrollt waagerecht.
    content_width: f32,
    /// Wechselt mit der Mail; dann steht die Anzeige wieder am linken Rand.
    key: i64,
    /// Was das Modell zuletzt von dieser Anzeige weiß: Breite und sichtbare Kacheln. Weicht es
    /// vom Gemessenen ab, meldet das Widget neu – auch wenn es selbst nichts geändert hat (eine
    /// andere Anzeige derselben Mail kann dazwischen gemeldet haben).
    known: Known,
    tiles: &'a BTreeMap<u32, Handle>,
    /// Liegt der Zeiger auf einem Link? (Handzeiger)
    on_link: bool,
    /// Ist Text markiert?
    selected: bool,
    paper: Color,
    border: Color,
    /// Griff der waagerechten Leiste.
    grip: Colors,
    on_width: Box<dyn Fn(f32) -> Message + 'a>,
    on_visible: Box<dyn Fn(u32, u32) -> Message + 'a>,
    on_pointer: Box<dyn Fn(Option<Point>) -> Message + 'a>,
    on_click: Box<dyn Fn(Point) -> Message + 'a>,
    on_pick: Box<dyn Fn(Pick) -> Message + 'a>,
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
        key: i64,
        known: Known,
        tiles: &'a BTreeMap<u32, Handle>,
        on_link: bool,
        selected: bool,
        paper: Color,
        border: Color,
        grip: Colors,
        on_width: impl Fn(f32) -> Message + 'a,
        on_visible: impl Fn(u32, u32) -> Message + 'a,
        on_pointer: impl Fn(Option<Point>) -> Message + 'a,
        on_click: impl Fn(Point) -> Message + 'a,
        on_pick: impl Fn(Pick) -> Message + 'a,
    ) -> Self {
        Self {
            height: height.max(1.0),
            content_width,
            key,
            known,
            tiles,
            on_link,
            selected,
            paper,
            border,
            grip,
            on_width: Box::new(on_width),
            on_visible: Box::new(on_visible),
            on_pointer: Box::new(on_pointer),
            on_click: Box::new(on_click),
            on_pick: Box::new(on_pick),
        }
    }

    /// Klick außerhalb: Auswahl aufheben.
    fn blur(&self, state: &mut State, shell: &mut Shell<'_, Message>) {
        state.focused = false;
        state.dragging = false;
        if self.selected {
            shell.publish((self.on_pick)(Pick::Select(Select::Clear)));
        }
    }

    /// Waagerechte Maße in einer Anzeige dieser Breite; `None`, wenn das Dokument hineinpasst.
    fn sideways(&self, state: &State, width: f32) -> Option<Metrics> {
        let max = self.content_width - width;
        (max > 0.5).then(|| Metrics {
            viewport: width,
            content: self.content_width,
            // Neue Mail: wieder am linken Rand (der Zustand zieht beim nächsten Ereignis nach).
            offset: if state.key == Some(self.key) {
                state.scroll_x.clamp(0.0, max)
            } else {
                0.0
            },
        })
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

/// Die waagerechte Leiste: am unteren Rand des sichtbaren Teils der Anzeige, damit sie auch bei
/// langen Mails erreichbar ist.
pub fn rail(bounds: Rectangle, viewport: Rectangle) -> Option<Rectangle> {
    let visible = bounds.intersection(&viewport)?;
    let height = BAR.min(visible.height);
    Some(Rectangle {
        x: bounds.x,
        y: visible.y + visible.height - height,
        width: bounds.width,
        height,
    })
}

/// Waagerechte Bewegung eines Mausrad-Ereignisses (Pixel, nach rechts positiv) und ob es auch
/// senkrecht bewegt. Umschalt macht aus dem senkrechten Rad ein waagerechtes, wie bei Iced (macOS
/// tauscht die Achsen dabei schon selbst).
pub fn sideways_delta(delta: mouse::ScrollDelta, shift: bool) -> (f32, bool) {
    let (x, y) = match delta {
        mouse::ScrollDelta::Lines { x, y } => {
            let (x, y) = if cfg!(target_os = "macos") && shift {
                (y, x)
            } else {
                (x, y)
            };
            let (x, y) = if shift { (y, x) } else { (x, y) };
            (x * LINE, y * LINE)
        }
        mouse::ScrollDelta::Pixels { x, y } => (x, y),
    };
    (-x, y != 0.0)
}

#[derive(Default)]
struct State {
    pointer: Option<Point>,
    pressed: Option<Point>,
    /// Zuletzt hier hineingeklickt (Strg+A, Strg+C wirken dann hier).
    focused: bool,
    /// Maustaste beim Markieren gedrückt.
    dragging: bool,
    /// Zuletzt gemeldeter Punkt beim Markieren.
    sent: Option<Point>,
    last_click: Option<mouse::Click>,
    modifiers: keyboard::Modifiers,
    /// Waagerechte Verschiebung (logische Pixel).
    scroll_x: f32,
    /// Mail, für die `scroll_x` gilt.
    key: Option<i64>,
    /// Griff der Leiste gezogen: Abstand des Zeigers vom linken Rand des Griffs.
    grabbed: Option<f32>,
    /// Zeiger über der Leiste (Hervorhebung).
    over_rail: bool,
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
        // Scrollt die Anzeige, bekommt die Leiste unter dem Dokument Platz: am Ende der Mail
        // liegt sie dann nicht über deren letzter Zeile.
        let bar = if self.content_width - limits.max().width > 0.5 {
            BAR
        } else {
            0.0
        };
        layout::atomic(limits, Length::Fill, self.height + bar)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        let state = tree.state.downcast_ref::<State>();
        let sideways = self.sideways(state, bounds.width);
        let dx = sideways.map_or(0.0, |m| m.offset);
        let width = (self.content_width - dx).min(bounds.width).max(1.0);
        let paper = Rectangle::new(bounds.position(), Size::new(width, self.height));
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
        // Eigene Ebene: Kacheln breiter als die Anzeige schneidet nicht jeder Renderer am
        // `clip` von `draw_image` ab (tiny-skia nicht), eine Ebene schon.
        renderer.with_layer(clip, |renderer| {
            for (index, handle) in self.tiles {
                let top = *index as f32 * TILE_HEIGHT;
                if top >= self.height {
                    continue;
                }
                let tile = Rectangle::new(
                    Point::new(bounds.x - dx, bounds.y + top),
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
        });
        // Die waagerechte Leiste: nur der Griff, wie bei der senkrechten.
        let (Some(m), Some(rail)) = (sideways, rail(bounds, *viewport)) else {
            return;
        };
        let Some((left, w)) = scroll_grip::grip_span(rail.x, rail.width, m) else {
            return;
        };
        let active = state.grabbed.is_some() || cursor.is_over(rail);
        let thickness = if active { 8.0 } else { 6.0 };
        let quad = renderer::Quad {
            bounds: Rectangle {
                x: left + 2.0,
                y: rail.y + (rail.height - thickness) / 2.0,
                width: (w - 4.0).max(thickness),
                height: thickness,
            },
            border: Border {
                radius: (thickness / 2.0).into(),
                ..Border::default()
            },
            ..renderer::Quad::default()
        };
        let color = if active {
            self.grip.active
        } else {
            self.grip.grip
        };
        renderer.with_layer(clip, |renderer| {
            renderer.fill_quad(quad, Background::Color(color));
        });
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
        if state.key != Some(self.key) {
            state.key = Some(self.key);
            state.scroll_x = 0.0;
            state.grabbed = None;
        }
        let sideways = self.sideways(state, bounds.width);
        state.scroll_x = sideways.map_or(0.0, |m| m.offset);
        let dx = state.scroll_x;
        let area = bounds.intersection(viewport).unwrap_or_default();
        let rail = sideways.and_then(|_| rail(bounds, *viewport));
        if self.scroll_sideways(state, event, cursor, sideways, area, rail, shell) {
            return;
        }
        // Stelle im Widget (für das Menü) und im Dokument; die Leiste gehört nicht dazu.
        let local = cursor
            .position_in(bounds)
            .filter(|p| p.y <= self.height)
            .filter(|_| !rail.is_some_and(|r| cursor.is_over(r)));
        let inside = local
            .map(|p| Point::new(p.x + dx, p.y))
            .filter(|p| p.x <= self.content_width);
        if state.dragging
            && let Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) = event
        {
            // Beim Markieren auch über den Rand hinaus: an den Rand des Dokuments.
            if let Some(at) = cursor.position() {
                let p = Point::new(
                    (at.x - bounds.x + dx).clamp(0.0, self.content_width.max(0.0)),
                    (at.y - bounds.y).clamp(0.0, self.height),
                );
                if state.sent.is_none_or(|s| s.distance(p) >= SELECT_STEP) {
                    state.sent = Some(p);
                    shell.publish((self.on_pick)(Pick::Select(Select::Extend(p.x, p.y))));
                }
            }
            return;
        }
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => state.modifiers = *m,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                physical_key,
                modifiers,
                ..
            }) if state.focused && modifiers.command() => match key.to_latin(*physical_key) {
                Some('c') if self.selected => {
                    shell.publish((self.on_pick)(Pick::Copy));
                    shell.capture_event();
                }
                Some('a') => {
                    shell.publish((self.on_pick)(Pick::Select(Select::All)));
                    shell.capture_event();
                }
                _ => {}
            },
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
                let (Some(p), Some(at)) = (inside, cursor.position()) else {
                    self.blur(state, shell);
                    return;
                };
                let click = mouse::Click::new(at, mouse::Button::Left, state.last_click);
                state.last_click = Some(click);
                state.focused = true;
                state.dragging = true;
                state.sent = Some(p);
                let op = match click.kind() {
                    mouse::click::Kind::Single if state.modifiers.shift() => {
                        Select::Extend(p.x, p.y)
                    }
                    mouse::click::Kind::Single => Select::Start(p.x, p.y),
                    mouse::click::Kind::Double => Select::Word(p.x, p.y),
                    mouse::click::Kind::Triple => Select::Paragraph(p.x, p.y),
                };
                shell.publish((self.on_pick)(Pick::Select(op)));
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                match (inside, local) {
                    (Some(_), Some(at)) if self.selected => {
                        shell.publish((self.on_pick)(Pick::Menu(at)));
                        shell.capture_event();
                    }
                    (Some(_), _) => {}
                    (None, _) => self.blur(state, shell),
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(_)) if inside.is_none() => {
                self.blur(state, shell);
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.dragging {
                    state.dragging = false;
                    shell.publish((self.on_pick)(Pick::Done));
                }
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
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let on_rail = self
            .sideways(state, bounds.width)
            .and_then(|_| rail(bounds, *viewport))
            .is_some_and(|r| cursor.is_over(r));
        if state.grabbed.is_some() {
            mouse::Interaction::Grabbing
        } else if state.dragging {
            mouse::Interaction::Text
        } else if on_rail {
            mouse::Interaction::None
        } else if self.on_link && cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
}

impl<Message> HtmlView<'_, Message> {
    /// Waagerecht scrollen: Griff ziehen, in die Leiste klicken, Mausrad über dem sichtbaren
    /// Teil `area`. `true`, wenn das Ereignis damit erledigt ist.
    #[allow(clippy::too_many_arguments)]
    fn scroll_sideways(
        &self,
        state: &mut State,
        event: &Event,
        cursor: mouse::Cursor,
        sideways: Option<Metrics>,
        area: Rectangle,
        rail: Option<Rectangle>,
        shell: &mut Shell<'_, Message>,
    ) -> bool {
        let (Some(m), Some(rail)) = (sideways, rail) else {
            state.grabbed = None;
            state.over_rail = false;
            return false;
        };
        let span = scroll_grip::grip_span(rail.x, rail.width, m);
        let scroll_to = |state: &mut State, left: f32, w: f32, shell: &mut Shell<'_, Message>| {
            state.scroll_x = scroll_grip::offset_for(left, rail.x, rail.width, w, m);
            shell.request_redraw();
        };
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let (Some(p), Some((left, w))) = (cursor.position_over(rail), span) else {
                    return false;
                };
                // Auf den Griff: dort festhalten; daneben: Griff mittig unter den Zeiger.
                let grab = if (left..left + w).contains(&p.x) {
                    p.x - left
                } else {
                    w / 2.0
                };
                state.grabbed = Some(grab);
                scroll_to(state, p.x - grab, w, shell);
                shell.capture_event();
                true
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let over = cursor.is_over(rail);
                if over != state.over_rail {
                    state.over_rail = over;
                    shell.request_redraw();
                }
                match (state.grabbed, span) {
                    (Some(grab), Some((_, w))) => {
                        scroll_to(state, position.x - grab, w, shell);
                        shell.capture_event();
                        true
                    }
                    _ => false,
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.grabbed.is_some() =>
            {
                state.grabbed = None;
                shell.capture_event();
                shell.request_redraw();
                true
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                if !cursor.is_over(area) {
                    return false;
                }
                let (dx, vertical) = sideways_delta(*delta, state.modifiers.shift());
                if dx == 0.0 {
                    return false;
                }
                let before = state.scroll_x;
                state.scroll_x = (before + dx).clamp(0.0, m.content - m.viewport);
                if state.scroll_x != before {
                    shell.request_redraw();
                }
                // Schräg gewischt: Den senkrechten Teil übernimmt der umgebende Bildlauf.
                if !vertical {
                    shell.capture_event();
                }
                !vertical
            }
            _ => false,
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
    /// Die waagerechte Leiste sitzt am unteren Rand des sichtbaren Teils, auch wenn die Mail
    /// weiter unten weitergeht.
    #[test]
    fn rail_sits_at_the_bottom_of_what_is_visible() {
        let bounds = Rectangle::new(Point::new(20.0, 100.0), Size::new(400.0, 2000.0));
        let view = |y: f32| Rectangle::new(Point::new(0.0, y), Size::new(600.0, 800.0));
        assert_eq!(
            rail(bounds, view(0.0)),
            Some(Rectangle::new(
                Point::new(20.0, 800.0 - BAR),
                Size::new(400.0, BAR)
            ))
        );
        // Ganz unten: am Ende der Anzeige.
        assert_eq!(rail(bounds, view(1500.0)).map(|r| r.y), Some(2100.0 - BAR));
        assert_eq!(rail(bounds, view(3000.0)), None);
    }

    /// Umschalt+Mausrad und waagerechtes Wischen scrollen waagerecht; schräg gewischt bewegt
    /// auch senkrecht (das übernimmt der umgebende Bildlauf).
    #[test]
    fn wheel_moves_sideways() {
        use mouse::ScrollDelta::{Lines, Pixels};
        // Was das System mit Umschalt meldet: macOS tauscht die Achsen selbst.
        let shifted_down = if cfg!(target_os = "macos") {
            Lines { x: -1.0, y: 0.0 }
        } else {
            Lines { x: 0.0, y: -1.0 }
        };
        assert_eq!(sideways_delta(shifted_down, true), (60.0, false));
        // Ohne Umschalt bleibt das Rad senkrecht.
        let (dx, vertical) = sideways_delta(Lines { x: 0.0, y: -1.0 }, false);
        assert_eq!(dx, 0.0);
        assert!(vertical);
        assert_eq!(
            sideways_delta(Pixels { x: -30.0, y: 0.0 }, false),
            (30.0, false)
        );
        assert_eq!(
            sideways_delta(Pixels { x: 12.0, y: 5.0 }, false),
            (-12.0, true)
        );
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
