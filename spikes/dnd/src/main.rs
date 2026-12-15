//! Spike M01: Listenzeilen auf Baum-Einträge ziehen, ohne Zusatz-Crate.
//!
//! Wegwerf-Code. Bausteine aus Iced 0.14: `mouse_area` (Drücken auf Zeile, Betreten/Verlassen der
//! Ziele), `stack` + `pin` (Geister-Element am Zeiger, ohne Interaktion – blockiert die Ziele
//! darunter nicht), globale Zeigerposition per `event::listen_with` (hier im Test simuliert).
//! Prüft headless mit `iced_test`, ob die Ereignisse ankommen, und schreibt Schnappschüsse.
//!
//!     ICED_TEST_BACKEND=tiny-skia cargo run -p spike-dnd

use iced::widget::{column, container, mouse_area, pin, row, stack, text};
use iced::{Color, Element, Event, Length, Point, mouse};
use iced_test::Simulator;

const FOLDERS: [&str; 3] = ["Posteingang", "Archiv", "Rechnungen"];
const FOLDER_H: f32 = 30.0;
const ROW_H: f32 = 40.0;
const TREE_W: f32 = 200.0;
const DRAG_THRESHOLD: f32 = 4.0;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Press(usize),
    EnterFolder(usize),
    ExitFolder(usize),
    Cursor(Point),
    Release,
}

#[derive(Default)]
struct State {
    pressed: Option<(usize, Point)>,
    dragging: Option<usize>,
    cursor: Point,
    hover: Option<usize>,
    dropped: Option<(usize, usize)>,
}

impl State {
    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Press(i) => self.pressed = Some((i, self.cursor)),
            Msg::Cursor(p) => {
                self.cursor = p;
                if let Some((i, start)) = self.pressed
                    && self.dragging.is_none()
                    && start.distance(p) > DRAG_THRESHOLD
                {
                    self.dragging = Some(i);
                }
            }
            Msg::EnterFolder(f) => self.hover = Some(f),
            Msg::ExitFolder(f) => {
                if self.hover == Some(f) {
                    self.hover = None;
                }
            }
            Msg::Release => {
                if let (Some(i), Some(f)) = (self.dragging, self.hover) {
                    self.dropped = Some((i, f));
                }
                self.pressed = None;
                self.dragging = None;
            }
        }
    }

    fn view(&self) -> Element<'_, Msg> {
        let tree = column(FOLDERS.iter().enumerate().map(|(f, name)| {
            let active = self.dragging.is_some() && self.hover == Some(f);
            mouse_area(
                container(text(*name).size(13))
                    .padding([6, 10])
                    .width(TREE_W)
                    .height(FOLDER_H)
                    .style(move |_| container::Style {
                        background: active.then(|| Color::from_rgb8(0xD5, 0xEC, 0xEA).into()),
                        border: iced::Border {
                            color: if active { Color::from_rgb8(0x0F, 0x6E, 0x6E) } else { Color::TRANSPARENT },
                            width: 2.0,
                            radius: 6.0.into(),
                        },
                        ..container::Style::default()
                    }),
            )
            .on_enter(Msg::EnterFolder(f))
            .on_exit(Msg::ExitFolder(f))
            .into()
        }));
        let list = column((0..8).map(|i| {
            let faded = self.dragging == Some(i);
            mouse_area(
                container(text(format!("Mail {i}: Betreff")).size(13).color(if faded {
                    Color::from_rgb8(0x99, 0x99, 0x99)
                } else {
                    Color::BLACK
                }))
                .padding([10, 12])
                .width(Length::Fill)
                .height(ROW_H),
            )
            .on_press(Msg::Press(i))
            .into()
        }));
        let base = row![tree, list];
        let mut layers = stack![base].width(Length::Fill).height(Length::Fill);
        if let Some(i) = self.dragging {
            let ghost = container(text(format!("Mail {i}")).size(13))
                .padding([4, 8])
                .style(|_| container::Style {
                    background: Some(Color::from_rgba8(0x0F, 0x6E, 0x6E, 0.9).into()),
                    text_color: Some(Color::WHITE),
                    border: iced::Border { radius: 6.0.into(), ..Default::default() },
                    ..container::Style::default()
                });
            // Geist direkt unter dem Zeiger: Ziele darunter müssen trotzdem Betreten melden.
            layers = layers.push(pin(ghost).x(self.cursor.x - 10.0).y(self.cursor.y - 10.0));
        }
        layers.into()
    }
}

fn sim(state: &State) -> Simulator<'_, Msg> {
    Simulator::with_size(iced::Settings::default(), (600.0, 340.0), state.view())
}

fn moved(p: Point) -> Event {
    Event::Mouse(mouse::Event::CursorMoved { position: p })
}

fn main() {
    let mut state = State::default();
    let mut results: Vec<(&str, bool)> = Vec::new();
    let snap_dir = std::env::var("SNAP_DIR").ok();

    // 1. Drücken auf Zeile 3.
    let row3 = Point::new(TREE_W + 50.0, ROW_H * 3.5);
    state.update(Msg::Cursor(row3));
    let mut ui = sim(&state);
    ui.point_at(row3);
    let _ = ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))]);
    let msgs: Vec<Msg> = ui.into_messages().collect();
    results.push(("Drücken auf Zeile meldet die Zeile", msgs.contains(&Msg::Press(3))));
    for m in msgs {
        state.update(m);
    }

    // 2. Zeiger bewegt sich über die Schwelle: Ziehen beginnt (globale Position aus listen_with).
    let over_archiv = Point::new(80.0, FOLDER_H * 1.5);
    state.update(Msg::Cursor(Point::new(row3.x - 20.0, row3.y)));
    results.push(("Ziehen beginnt nach Schwelle", state.dragging == Some(3)));

    // 3. Zeiger über „Archiv“, Geist liegt direkt unter dem Zeiger.
    state.update(Msg::Cursor(over_archiv));
    let mut ui = sim(&state);
    ui.point_at(Point::ORIGIN);
    let _ = ui.simulate([moved(Point::new(300.0, 300.0))]);
    ui.point_at(over_archiv);
    let _ = ui.simulate([moved(over_archiv)]);
    let msgs: Vec<Msg> = ui.into_messages().collect();
    results.push((
        "Ziel meldet Betreten trotz Geist darüber",
        msgs.contains(&Msg::EnterFolder(1)),
    ));
    for m in msgs {
        state.update(m);
    }

    // 4. Schnappschuss mit Hervorhebung.
    if let Some(dir) = &snap_dir {
        let mut ui = sim(&state);
        ui.point_at(over_archiv);
        let ok = ui
            .snapshot(&iced::Theme::Light)
            .and_then(|s| s.matches_image(std::path::Path::new(dir).join("dnd-hover.png")))
            .is_ok();
        results.push(("Schnappschuss mit Drop-Hervorhebung geschrieben", ok));
    }

    // 5. Loslassen: Drop auf Archiv.
    state.update(Msg::Release);
    results.push(("Loslassen über Ziel ergibt Drop (Zeile 3 → Archiv)", state.dropped == Some((3, 1))));

    // 6. Abbruch: Loslassen außerhalb eines Ziels ergibt keinen Drop.
    let mut s2 = State::default();
    s2.update(Msg::Press(2));
    s2.update(Msg::Cursor(Point::new(500.0, 300.0)));
    s2.update(Msg::Release);
    results.push(("Loslassen außerhalb: kein Drop", s2.dropped.is_none() && s2.dragging.is_none()));

    for (name, ok) in results {
        println!("{} {name}", if ok { "ok  " } else { "FAIL" });
    }
}
