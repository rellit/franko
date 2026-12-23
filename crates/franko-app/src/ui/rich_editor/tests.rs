//! Headless-UI-Tests des Editor-Widgets mit `iced_test`, wie im Spike `spikes/wysiwyg`: Jeder
//! Schritt baut die Oberfläche neu, schickt Eingaben und wendet die Aktionen auf das Modell an.

use std::collections::{BTreeSet, HashMap};

use franko_core::richtext::{Block, Document, Editor, Kind, Mark, Pos, Run, Style};
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::widget::image::Handle;
use iced::{Color, Element, Event, Point, Settings, Size, mouse};
use iced_test::Simulator;

use super::*;
use crate::ui::style;

const W: f32 = 640.0;
const H: f32 = 480.0;
const PAD: f32 = 16.0;
const SIZE: f32 = 15.0;
/// Wortweise springen und löschen: Strg, unter macOS Wahltaste (wie `Modifiers::jump`).
const JUMP: Modifiers = if cfg!(target_os = "macos") {
    Modifiers::ALT
} else {
    Modifiers::CTRL
};

fn colors() -> Colors {
    Colors {
        text: Color::BLACK,
        secondary: Color::from_rgb(0.4, 0.4, 0.4),
        placeholder: Color::from_rgb(0.6, 0.6, 0.6),
        link: Color::from_rgb(0.1, 0.3, 0.8),
        accent: Color::from_rgb(0.05, 0.45, 0.47),
        on_accent: Color::WHITE,
        selection: Color::from_rgb(0.8, 0.9, 0.9),
        quote: Color::from_rgb(0.8, 0.8, 0.8),
        spell: Color::from_rgb(0.85, 0.2, 0.15),
        missing: Color::from_rgb(0.95, 0.95, 0.95),
        grip: scroll_grip::Colors {
            grip: Color::from_rgb(0.8, 0.8, 0.8),
            active: Color::from_rgb(0.5, 0.5, 0.5),
        },
    }
}

fn settings() -> Settings {
    Settings {
        fonts: crate::FONTS.iter().map(|f| (*f).into()).collect(),
        default_font: style::INTER,
        default_text_size: SIZE.into(),
        ..Settings::default()
    }
}

struct App {
    editor: Editor,
    images: HashMap<i64, Handle>,
    misspelled: BTreeSet<String>,
    focused: bool,
}

impl App {
    fn new(doc: Document) -> Self {
        let mut app = Self {
            editor: Editor::new(doc),
            images: HashMap::new(),
            misspelled: BTreeSet::new(),
            focused: true,
        };
        // Lädt die Schriften in das globale Schriftsystem, bevor `point` misst.
        app.step(|_| {});
        app
    }

    fn view(&self) -> Element<'_, Action> {
        RichEditor::new(&self.editor, colors(), |a| a)
            .images(&self.images)
            .misspelled(&self.misspelled)
            .size(SIZE)
            .padding(PAD)
            .autofocus(self.focused)
            .into()
    }

    /// Ein Schritt: Oberfläche bauen, Eingaben schicken, Aktionen anwenden.
    fn step(&mut self, f: impl FnOnce(&mut Simulator<'_, Action>)) -> Vec<Action> {
        let actions: Vec<Action> = {
            let mut ui = Simulator::with_size(settings(), Size::new(W, H), self.view());
            f(&mut ui);
            ui.into_messages().collect()
        };
        for a in actions.clone() {
            apply(&mut self.editor, a);
        }
        actions
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) -> Vec<Action> {
        self.step(|ui| {
            ui.simulate([
                Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)),
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: key.clone(),
                    modified_key: key,
                    physical_key: keyboard::key::Physical::Unidentified(
                        keyboard::key::NativeCode::Unidentified,
                    ),
                    location: keyboard::Location::Standard,
                    modifiers,
                    text: None,
                    repeat: false,
                }),
            ]);
        })
    }

    fn named(&mut self, n: Named, modifiers: Modifiers) -> Vec<Action> {
        self.key(Key::Named(n), modifiers)
    }

    /// Kürzel mit Strg, unter macOS mit Befehlstaste.
    fn ctrl(&mut self, c: &str) -> Vec<Action> {
        self.key(Key::Character(c.into()), Modifiers::COMMAND)
    }

    fn state(&self) -> State {
        let mut st = State {
            pad: (PAD, PAD),
            viewport: H,
            ..State::default()
        };
        st.lay_out(&self.input(), W - 2.0 * PAD, usize::MAX);
        st
    }

    fn input(&self) -> Input<'_> {
        Input {
            doc: self.editor.doc(),
            head: self.editor.head(),
            originals: None,
            metrics: Metrics::new(SIZE),
            font: style::INTER,
            colors: colors(),
        }
    }

    /// Fensterpunkt (Mitte des Cursors) einer Position.
    fn point(&self, p: Pos) -> Point {
        let st = self.state();
        let c = st.caret(self.editor.doc(), &Metrics::new(SIZE), p);
        Point::new(PAD + c.x + 0.5, PAD + c.y + c.height / 2.0)
    }

    /// Sichtbare Zeilen eines Textblocks: (Anfang, Ende) in Bytes.
    fn lines(&self, b: usize) -> Vec<(usize, usize)> {
        let st = self.state();
        let built = st.built(self.editor.doc(), b).expect("ausgelegt");
        lines(&built.para)
            .iter()
            .map(|l| (l.start, l.end))
            .collect()
    }

    fn click(&mut self, at: Point) -> Vec<Action> {
        self.step(|ui| {
            ui.point_at(at);
            ui.simulate([
                Event::Mouse(mouse::Event::CursorMoved { position: at }),
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ]);
        })
    }

    fn drag(&mut self, from: Point, to: Point) -> Vec<Action> {
        self.step(|ui| {
            ui.point_at(from);
            ui.simulate([
                Event::Mouse(mouse::Event::CursorMoved { position: from }),
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            ]);
            let mid = Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
            for p in [mid, to] {
                ui.point_at(p);
                ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: p })]);
            }
            ui.simulate([Event::Mouse(mouse::Event::ButtonReleased(
                mouse::Button::Left,
            ))]);
        })
    }

    fn text(&self, b: usize) -> String {
        self.editor.doc().text(b)
    }
}

const LONG: &str = "Franko ist ein schlanker, aber vollständiger Mailclient. Er liest nur aus dem \
                    Cache, hält den Server für die Wahrheit und zeigt formatierten Text so, wie \
                    er hinausgeht. Dieser Absatz ist lang genug, damit er umbricht.";

fn sample() -> Document {
    Document::new(vec![
        Block::paragraph(LONG),
        Block::paragraph("Hallo Welt"),
        Block::text(Kind::Bullet, vec![Run::new("Punkt eins", Style::default())]),
        Block::text(Kind::Bullet, vec![Run::new("Punkt zwei", Style::default())]),
    ])
}

#[test]
fn click_places_the_cursor() {
    let mut app = App::new(sample());
    let at = app.point(Pos::new(1, 6));
    app.click(at);
    assert_eq!(app.editor.head(), Pos::new(1, 6));
    assert!(!app.editor.has_selection());

    // Umschalt+Klick erweitert die Auswahl.
    let to = app.point(Pos::new(2, 5));
    app.step(|ui| {
        ui.point_at(to);
        ui.simulate([
            Event::Keyboard(keyboard::Event::ModifiersChanged(Modifiers::SHIFT)),
            Event::Mouse(mouse::Event::CursorMoved { position: to }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
    });
    assert_eq!(app.editor.selection(), (Pos::new(1, 6), Pos::new(2, 5)));
}

#[test]
fn arrows_follow_soft_breaks_and_cross_blocks() {
    let mut app = App::new(sample());
    let lines = app.lines(0);
    assert!(lines.len() >= 3, "der lange Absatz bricht um: {lines:?}");

    app.editor.move_to(Pos::new(0, 0), false);
    app.named(Named::ArrowDown, Modifiers::empty());
    assert_eq!(
        app.editor.head(),
        Pos::new(0, lines[1].0),
        "nächste sichtbare Zeile"
    );
    for _ in 1..lines.len() {
        app.named(Named::ArrowDown, Modifiers::empty());
    }
    assert_eq!(app.editor.head(), Pos::new(1, 0), "über die Blockgrenze");
    app.named(Named::ArrowUp, Modifiers::empty());
    let head = app.editor.head();
    assert_eq!(head.block, 0);
    assert!(
        head.offset >= lines[lines.len() - 1].0,
        "letzte Zeile: {head:?}"
    );

    // Links/rechts über Blockgrenzen.
    app.editor.move_to(Pos::new(1, 0), false);
    app.named(Named::ArrowLeft, Modifiers::empty());
    assert_eq!(app.editor.head(), Pos::new(0, LONG.len()));
    app.named(Named::ArrowRight, Modifiers::empty());
    assert_eq!(app.editor.head(), Pos::new(1, 0));

    // Strg+Pfeil springt wortweise.
    app.named(Named::ArrowRight, JUMP);
    assert_eq!(app.editor.head(), Pos::new(1, 5));
    app.named(Named::ArrowLeft, JUMP);
    assert_eq!(app.editor.head(), Pos::new(1, 0));
}

#[test]
fn home_and_end_stay_on_the_visible_line() {
    let mut app = App::new(sample());
    let lines = app.lines(0);
    app.editor.move_to(Pos::new(0, lines[1].0 + 3), false);
    app.named(Named::End, Modifiers::empty());
    let end = app.editor.head();
    assert_eq!(end.block, 0);
    assert!(
        end.offset <= lines[1].1 && end.offset > lines[1].0,
        "Ende der sichtbaren Zeile, vor dem Umbruch: {end:?} in {lines:?}"
    );
    assert!(!LONG[..end.offset].ends_with(' '));
    app.named(Named::Home, Modifiers::empty());
    assert_eq!(app.editor.head(), Pos::new(0, lines[1].0));

    app.ctrl_named(Named::End);
    assert_eq!(app.editor.head(), app.editor.doc().end());
    app.ctrl_named(Named::Home);
    assert_eq!(app.editor.head(), Pos::new(0, 0));
}

#[test]
fn shift_selects_and_ctrl_b_formats() {
    let mut app = App::new(sample());
    app.editor.move_to(Pos::new(1, 0), false);
    for _ in 0..5 {
        app.named(Named::ArrowRight, Modifiers::SHIFT);
    }
    assert_eq!(app.editor.selection(), (Pos::new(1, 0), Pos::new(1, 5)));
    let actions = app.ctrl("b");
    assert_eq!(actions, vec![Action::Toggle(Mark::Bold)]);
    let runs = app.editor.doc().blocks[1].runs().unwrap().to_vec();
    assert_eq!(runs[0].text, "Hallo");
    assert!(runs[0].style.bold);
    assert!(!runs[1].style.bold);

    // Umschalt+Pfeil runter erweitert über die Blockgrenze.
    app.named(Named::ArrowDown, Modifiers::SHIFT);
    let (from, to) = app.editor.selection();
    assert_eq!(from, Pos::new(1, 0));
    assert_eq!(to.block, 2);

    // Pfeil ohne Umschalt hebt die Auswahl am Rand auf.
    app.named(Named::ArrowLeft, Modifiers::empty());
    assert_eq!(app.editor.head(), Pos::new(1, 0));
    assert!(!app.editor.has_selection());
}

/// B12: Fett mitten im Wort. cosmic-text 0.15.0 setzte reine ASCII-Wörter ganz in der Schrift
/// ihres ersten Zeichens; „sfsdfds“ mit fettem „fsd“ blieb so normal, mit fettem Anfang wurde es
/// ganz fett. Gemessen an der Breite des Worts (Cursor am Ende).
#[test]
fn bold_inside_a_word_is_drawn_bold_only_there() {
    let word = |runs: &[(&str, bool)]| {
        let runs = runs
            .iter()
            .map(|(t, bold)| {
                Run::new(
                    *t,
                    Style {
                        bold: *bold,
                        ..Style::default()
                    },
                )
            })
            .collect();
        let app = App::new(Document::new(vec![Block::text(Kind::Paragraph, runs)]));
        app.point(Pos::new(0, 7)).x
    };
    let plain = word(&[("sfsdfds", false)]);
    let bold = word(&[("sfsdfds", true)]);
    assert!(bold > plain + 1.0, "fett ist breiter: {plain} → {bold}");
    for (name, runs) in [
        ("Mitte", [("s", false), ("fsd", true), ("fds", false)]),
        ("Anfang", [("sfs", true), ("dfd", false), ("s", false)]),
        ("Ende", [("sfs", false), ("d", false), ("fds", true)]),
    ] {
        let part = word(&runs);
        assert!(
            plain + 0.5 < part && part + 0.5 < bold,
            "{name}: nur der fette Teil fett ({plain} < {part} < {bold})"
        );
    }
    // Ebenso kursiv in einem Wort mit Umlaut (anderer Weg in cosmic-text).
    let mut app = App::new(Document::from_plain("Größe"));
    let before = app.point(Pos::new(0, 7)).x;
    app.editor.select(Pos::new(0, 0), Pos::new(0, 2));
    app.editor.toggle(Mark::Bold);
    assert!(app.point(Pos::new(0, 7)).x > before + 0.5);
}

#[test]
fn double_and_triple_click_select_word_and_block() {
    let mut app = App::new(sample());
    let at = app.point(Pos::new(1, 8));
    let press = |ui: &mut Simulator<'_, Action>, n: usize| {
        ui.point_at(at);
        ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: at })]);
        for _ in 0..n {
            ui.simulate([
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ]);
        }
    };
    app.step(|ui| press(ui, 2));
    assert_eq!(app.editor.selection(), (Pos::new(1, 6), Pos::new(1, 10)));
    app.step(|ui| press(ui, 3));
    assert_eq!(app.editor.selection(), (Pos::new(1, 0), Pos::new(1, 10)));
}

#[test]
fn typing_enter_and_backspace_go_to_the_model() {
    let mut app = App::new(Document::from_plain("Hallo"));
    app.editor.move_to(Pos::new(0, 5), false);
    app.step(|ui| {
        ui.typewrite(" Welt");
    });
    assert_eq!(app.text(0), "Hallo Welt");
    app.named(Named::Enter, Modifiers::empty());
    app.step(|ui| {
        ui.typewrite("- Liste");
    });
    assert_eq!(
        app.editor.doc().blocks[1].kind(),
        Some(Kind::Bullet),
        "Schnellformat"
    );
    assert_eq!(app.text(1), "Liste");
    app.named(Named::Backspace, JUMP);
    assert_eq!(app.text(1), "");
    // Tab rückt in Listen ein – nur mit einem Listenpunkt davor; hier bleibt es bei Ebene 0.
    let actions = app.named(Named::Tab, Modifiers::empty());
    assert_eq!(actions, vec![Action::Indent(true)]);

    // Strg+Z nimmt zurück, Strg+Umschalt+Z stellt wieder her.
    let before = app.editor.doc().clone();
    app.ctrl("z");
    assert_ne!(app.editor.doc(), &before);
    app.key(
        Key::Character("z".into()),
        Modifiers::COMMAND | Modifiers::SHIFT,
    );
    assert_eq!(app.editor.doc(), &before);
}

#[test]
fn without_focus_keys_are_left_alone() {
    let mut app = App::new(Document::from_plain("Hallo"));
    app.focused = false;
    let actions = app.step(|ui| {
        ui.typewrite("x");
    });
    assert!(actions.is_empty());
    // Ein Klick fokussiert, danach kommt Text an.
    let at = app.point(Pos::new(0, 5));
    let actions = app.step(|ui| {
        ui.point_at(at);
        ui.simulate([
            Event::Mouse(mouse::Event::CursorMoved { position: at }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
        ui.typewrite("!");
    });
    assert_eq!(
        actions,
        vec![
            Action::Move(Pos::new(0, 5), false),
            Action::Type("!".into())
        ]
    );
    assert_eq!(app.text(0), "Hallo!");
}

#[test]
fn shortcuts_for_the_app_are_reported() {
    let mut app = App::new(Document::from_plain("Hallo"));
    assert_eq!(app.ctrl("k"), vec![Action::Link]);
    assert_eq!(app.ctrl("c"), vec![Action::Copy]);
    assert_eq!(app.ctrl("x"), vec![Action::Cut]);
    assert_eq!(app.ctrl("v"), vec![Action::Paste]);
    assert_eq!(
        app.named(Named::Enter, Modifiers::COMMAND),
        vec![Action::Send]
    );
    assert_eq!(app.text(0), "Hallo", "nichts davon ändert den Text");

    // Rechtsklick meldet Position und Punkt.
    let at = app.point(Pos::new(0, 2));
    let actions = app.step(|ui| {
        ui.point_at(at);
        ui.simulate([
            Event::Mouse(mouse::Event::CursorMoved { position: at }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
        ]);
    });
    assert_eq!(actions, vec![Action::Context(Pos::new(0, 2), at)]);
}

fn with_image() -> Document {
    Document::new(vec![
        Block::paragraph("Vorher"),
        Block::image(7, (800, 400), 240),
        Block::paragraph("Nachher"),
    ])
}

#[test]
fn image_is_selected_by_click_and_resized_at_the_handle() {
    let mut app = App::new(with_image());
    let st = app.state();
    let l = st.laid[1];
    // Klick ins Bild wählt es.
    app.click(Point::new(PAD + l.x + l.w / 2.0, PAD + l.y + l.h / 2.0));
    assert_eq!(app.editor.selection(), (Pos::new(1, 0), Pos::new(1, 1)));

    // Am Griff um 100 px nach rechts ziehen.
    let handle = handle_rect(l.rect());
    let from = Point::new(PAD + handle.center_x(), PAD + handle.center_y());
    let actions = app.drag(from, Point::new(from.x + 100.0, from.y + 50.0));
    assert!(matches!(actions.first(), Some(Action::Resize(1, _, true))));
    assert_eq!(app.editor.doc().image_width(1), Some(340));
    assert!(app.state().laid[1].h > l.h, "Seitenverhältnis bleibt");

    // Ein Schritt zurück stellt die vorherige Größe wieder her.
    app.ctrl("z");
    assert_eq!(app.editor.doc().image_width(1), Some(240));
}

#[test]
fn arrows_step_onto_images_and_delete_removes_them() {
    let mut app = App::new(with_image());
    app.editor.move_to(Pos::new(0, 0), false);
    app.named(Named::ArrowDown, Modifiers::empty());
    assert_eq!(app.editor.head().block, 1, "Bild ist ein Halt");
    app.named(Named::ArrowDown, Modifiers::empty());
    assert_eq!(app.editor.head().block, 2);
    // Vom Anfang der Zeile nach dem Bild: Rücktaste löscht das Bild.
    app.editor.move_to(Pos::new(2, 0), false);
    app.named(Named::Backspace, Modifiers::empty());
    assert_eq!(app.editor.doc().blocks.len(), 2);
    assert!(app.editor.doc().images().is_empty());
}

#[test]
fn the_cursor_is_kept_visible() {
    let lines: Vec<String> = (0..200).map(|i| format!("Zeile {i}")).collect();
    let mut app = App::new(Document::from_plain(&lines.join("\n")));
    app.editor.move_to(app.editor.doc().end(), false);
    let mut st = app.state();
    let m = Metrics::new(SIZE);
    assert!(st.reveal(app.editor.doc(), &m, app.editor.head()));
    let c = st.caret(app.editor.doc(), &m, app.editor.head());
    assert!(st.offset > 0.0);
    assert!(PAD + c.y >= st.offset && PAD + c.y + c.height <= st.offset + st.viewport);
    assert!(st.offset <= st.max_offset());

    app.editor.move_to(Pos::new(0, 0), false);
    assert!(st.reveal(app.editor.doc(), &m, app.editor.head()));
    assert_eq!(st.offset, 0.0);

    // Bild ab springt eine Seite weiter.
    app.step(|_| {});
    app.named(Named::PageDown, Modifiers::empty());
    let head = app.editor.head();
    assert!(head.block > 10, "eine Seite tiefer: {head:?}");
}

#[test]
fn long_mails_are_laid_out_step_by_step() {
    let lines: Vec<String> = (0..2000)
        .map(|i| format!("Absatz {i} mit etwas Text"))
        .collect();
    let app = App::new(Document::from_plain(&lines.join("\n")));
    let mut st = State {
        pad: (PAD, PAD),
        viewport: H,
        ..State::default()
    };
    st.lay_out(&app.input(), W - 2.0 * PAD, BUDGET);
    assert!(!st.complete, "erst der sichtbare Ausschnitt");
    let first = st.cache.built.len();
    assert!(first < 2000 && first > BUDGET);
    let mut rounds = 0;
    while !st.complete {
        st.lay_out(&app.input(), W - 2.0 * PAD, BUDGET);
        rounds += 1;
        assert!(rounds < 20);
    }
    assert_eq!(st.cache.built.len(), 2000);
}

#[test]
fn typing_in_a_long_mail_stays_fast() {
    let lines: Vec<String> = (0..2000)
        .map(|i| format!("Absatz {i}: Franko legt nur geänderte Blöcke neu aus."))
        .collect();
    let mut app = App::new(Document::from_plain(&lines.join("\n")));
    app.editor.move_to(Pos::new(1000, 0), false);
    let mut st = State {
        pad: (PAD, PAD),
        viewport: H,
        ..State::default()
    };
    let width = W - 2.0 * PAD;
    st.lay_out(&app.input(), width, usize::MAX);
    let m = Metrics::new(SIZE);
    // Ohne Optimierung (Testprofil, langsame CI-Rechner) mit Reserve; gemessen lokal ~2 ms.
    let limit = if cfg!(debug_assertions) {
        Duration::from_millis(15)
    } else {
        Duration::from_millis(5)
    };
    // Ein einzelner Ausreißer (Planer, parallele Tests auf dem CI-Rechner) zählt nicht: Von bis
    // zu drei Runden zählt die beste. Legte der Editor alle Blöcke neu aus, wäre jede Runde zu
    // langsam.
    let mut best = Duration::MAX;
    for _ in 0..3 {
        let mut worst = Duration::ZERO;
        for c in "Tastendruck".chars() {
            let start = Instant::now();
            apply(&mut app.editor, Action::Type(c.to_string()));
            st.lay_out(&app.input(), width, BUDGET);
            st.reveal(app.editor.doc(), &m, app.editor.head());
            worst = worst.max(start.elapsed());
        }
        best = best.min(worst);
        if best < limit {
            break;
        }
    }
    eprintln!("Tastendruck bei 2000 Absätzen: höchstens {best:?}");
    assert!(best < limit, "{best:?}");
}

#[test]
fn misspelled_words_are_found_by_the_spell_scanner() {
    let words: BTreeSet<String> = ["Feler".to_owned()].into();
    assert_eq!(
        wrong_words("Ein Feler, kein Fehler. Feler!", &words),
        vec![4..9, 24..29]
    );
    assert!(
        wrong_words("Felerhaft", &words).is_empty(),
        "nur ganze Wörter"
    );
}

impl App {
    fn ctrl_named(&mut self, n: Named) -> Vec<Action> {
        self.named(n, Modifiers::COMMAND)
    }
}

#[test]
fn input_method_composes_in_place_and_commits_once() {
    let ime = |e: input_method::Event| Event::InputMethod(e);
    let mut app = App::new(Document::from_plain("Hallo Welt"));
    app.editor.select(Pos::new(0, 6), Pos::new(0, 10));

    // Japanisch: Die Komposition ersetzt die Auswahl und steht vorläufig im Text.
    let actions = app.step(|ui| {
        ui.simulate([
            ime(input_method::Event::Opened),
            ime(input_method::Event::Preedit("にほ".into(), None)),
        ]);
    });
    assert_eq!(actions, vec![Action::Preedit(Some("にほ".into()))]);
    assert_eq!(app.editor.doc().text(0), "Hallo ");
    assert_eq!(app.editor.preedit(), Some("にほ"));
    let actions = app.step(|ui| {
        ui.simulate([
            ime(input_method::Event::Preedit("日本".into(), None)),
            ime(input_method::Event::Commit("日本".into())),
            ime(input_method::Event::Closed),
        ]);
    });
    assert_eq!(
        actions,
        vec![
            Action::Preedit(Some("日本".into())),
            Action::Preedit(None),
            Action::Type("日本".into()),
        ]
    );
    assert_eq!(app.editor.doc().text(0), "Hallo 日本");
    assert!(app.editor.preedit().is_none());

    // Tote Taste (´ dann e): leere Komposition zwischendurch, am Ende ein Zeichen.
    app.step(|ui| {
        ui.simulate([
            ime(input_method::Event::Preedit("´".into(), None)),
            ime(input_method::Event::Preedit(String::new(), None)),
            ime(input_method::Event::Commit("é".into())),
        ]);
    });
    assert_eq!(app.editor.doc().text(0), "Hallo 日本é");

    // Rückgängig holt die ersetzte Auswahl zurück.
    while app.editor.undo() {}
    assert_eq!(app.editor.doc().text(0), "Hallo Welt");
}
