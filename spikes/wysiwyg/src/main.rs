//! Spike F4: eigener WYSIWYG-Editor als Iced-Widget (Absätze, Formatierung, Listen, Zitat, Bild
//! mit Ziehgriff), gezeichnet mit Iced-`Paragraph`s; Cursor, Treffer und Bewegung aus den
//! cosmic-text-Läufen. Wegwerf-Code.
//!
//! Prüft headless mit `iced_test` und gibt eine Ergebnistabelle aus; mit `SNAP_DIR` Bilder.
//!
//!     ICED_TEST_BACKEND=tiny-skia SNAP_DIR=… cargo run --release -p spike-wysiwyg

mod doc;
mod editor;

use std::time::Instant;

use doc::{Content, Doc, Flag, Kind, Pos, Style, text_block};
use editor::{Action, Cache, Editor, caret_at, lay_out};
use iced::advanced::image::Handle;
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::widget::{container, scrollable};
use iced::{Color, Element, Event, Point, Settings, Size, Theme, mouse};
use iced_test::Simulator;

const W: f32 = 720.0;
const H: f32 = 900.0;
const PAD: f32 = 24.0;

struct App {
    doc: Doc,
    images: Vec<Handle>,
    misspelled: Vec<&'static str>,
}

impl App {
    fn view(&self) -> Element<'_, Action> {
        container(Editor::new(
            &self.doc,
            &self.images,
            &self.misspelled,
            |a| a,
        ))
        .padding(PAD)
        .style(|_| container::Style {
            background: Some(Color::WHITE.into()),
            ..Default::default()
        })
        .into()
    }

    fn update(&mut self, a: Action) {
        let d = &mut self.doc;
        match a {
            Action::Move(p, extend) => d.move_to(p, extend),
            Action::Insert(t) => d.insert(&t),
            Action::Enter => d.enter(),
            Action::Backspace => d.backspace(),
            Action::Delete => d.delete(),
            Action::Toggle(f) => d.toggle(f),
            Action::SetKind(k) => d.set_kind(k),
            Action::SelectAll => d.select_all(),
            Action::Undo => d.undo(),
            Action::Redo => d.redo(),
            Action::Copied(_) => {}
            Action::Preedit(p) => d.preedit = p,
            Action::Resize(b, w, first) => d.resize_image(b, w, first),
        }
    }

    /// Ein Schritt: Oberfläche bauen, Eingaben schicken, Nachrichten anwenden.
    fn step(&mut self, f: impl FnOnce(&mut Simulator<'_, Action>)) -> Vec<Action> {
        let msgs: Vec<Action> = {
            let mut ui = Simulator::with_size(Settings::default(), Size::new(W, H), self.view());
            f(&mut ui);
            ui.into_messages().collect()
        };
        for m in msgs.clone() {
            self.update(m);
        }
        msgs
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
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
        });
    }

    fn ctrl(&mut self, c: &str) {
        self.key(Key::Character(c.into()), Modifiers::CTRL);
    }

    fn named(&mut self, n: Named, modifiers: Modifiers) {
        self.key(Key::Named(n), modifiers);
    }

    /// Bildschirmpunkt (Mitte des Cursors) einer Position.
    fn point(&self, p: Pos) -> Point {
        let mut cache = Cache::default();
        let laid = lay_out(&self.doc, W - 2.0 * PAD, &mut cache);
        let c = caret_at(&self.doc, &laid, &cache, p);
        Point::new(PAD + c.x + 0.5, PAD + c.y + c.height / 2.0)
    }

    /// Position auf die nächste Zeichengrenze davor gerundet.
    fn at(&self, b: usize, o: usize) -> Pos {
        let t = self.doc.text(b);
        let mut o = o.min(t.len());
        while !t.is_char_boundary(o) {
            o -= 1;
        }
        Pos::new(b, o)
    }

    fn laid(&self) -> Vec<editor::Laid> {
        lay_out(&self.doc, W - 2.0 * PAD, &mut Cache::default())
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

    fn drag(&mut self, from: Point, to: Point) {
        self.step(|ui| {
            ui.point_at(from);
            ui.simulate([
                Event::Mouse(mouse::Event::CursorMoved { position: from }),
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            ]);
            ui.point_at(to);
            ui.simulate([
                Event::Mouse(mouse::Event::CursorMoved { position: to }),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ]);
        });
    }

    fn snap(&mut self, name: &str) {
        let Some(dir) = std::env::var_os("SNAP_DIR") else {
            return;
        };
        let path = std::path::Path::new(&dir).join(format!("{name}.png"));
        // `matches_image` schreibt nur, wenn die Datei fehlt, und hängt das Backend an.
        let _ =
            std::fs::remove_file(std::path::Path::new(&dir).join(format!("{name}-tiny-skia.png")));
        let mut ui = Simulator::with_size(Settings::default(), Size::new(W, H), self.view());
        let shot = ui.snapshot(&Theme::Light).expect("Schnappschuss");
        let _ = shot.matches_image(&path);
    }
}

fn s() -> Style {
    Style::default()
}
fn bold() -> Style {
    Style { bold: true, ..s() }
}
fn italic() -> Style {
    Style {
        italic: true,
        ..s()
    }
}
fn link() -> Style {
    Style {
        link: Some("https://example.org/entwurf".into()),
        ..s()
    }
}
fn under() -> Style {
    Style {
        underline: true,
        ..s()
    }
}

const LONG: &str = "Damit Hoch und Runter über weiche Umbrüche geprüft werden können, steht hier ein längerer Absatz. Er bricht im Fenster auf mehrere Zeilen um, und der Cursor soll beim Wechsel der Zeile ungefähr an derselben Stelle bleiben, auch wenn die Zeilen verschieden lang sind.";

fn sample() -> App {
    let doc = Doc::new(vec![
        text_block(Kind::Heading, &[("Angebot für das Sommerfest", s())]),
        text_block(
            Kind::Paragraph,
            &[
                ("Hallo Anna, ", s()),
                ("danke für die schnelle Antwort", bold()),
                (". Hier ist der ", s()),
                ("Entwurf", link()),
                (" mit einem Feher, damit die Wellenlinie zu sehen ist.", s()),
            ],
        ),
        text_block(Kind::Bullet, &[("Getränke und Essen", s())]),
        text_block(Kind::Bullet, &[("Musik ", s()), ("ab 18 Uhr", italic())]),
        text_block(Kind::Number, &[("Zusage bis Freitag", s())]),
        text_block(
            Kind::Number,
            &[("Anzahlung ", s()), ("überweisen", under())],
        ),
        text_block(Kind::Quote, &[("Wir freuen uns schon sehr!", s())]),
        Content::Image {
            image: 0,
            width: 240.0,
            natural: (400, 250),
        },
        text_block(Kind::Paragraph, &[(LONG, s())]),
        text_block(Kind::Paragraph, &[("Viele Grüße, Tim", s())]),
    ]);
    // Verlauf als Bild (statt einer Datei).
    let (w, h) = (400u32, 250u32);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            rgba.extend_from_slice(&[
                (60 + x * 150 / w) as u8,
                (120 + y * 100 / h) as u8,
                (170 - x * 60 / w) as u8,
                255,
            ]);
        }
    }
    App {
        doc,
        images: vec![Handle::from_rgba(w, h, rgba)],
        misspelled: vec!["Feher"],
    }
}

struct Report(Vec<(String, String)>);

impl Report {
    fn row(&mut self, check: &str, result: impl Into<String>) {
        let result = result.into();
        println!("| {check} | {result} |");
        self.0.push((check.into(), result));
    }
}

fn run_text(app: &App, b: usize, needle: &str) -> Option<Style> {
    let Content::Text { runs, .. } = &app.doc.blocks[b].content else {
        return None;
    };
    runs.iter()
        .find(|r| r.text.contains(needle))
        .map(|r| r.style.clone())
}

fn main() {
    let mut r = Report(Vec::new());
    println!("| Prüfung | Ergebnis |\n| --- | --- |");
    let mut app = sample();
    app.snap("1-darstellung");
    r.row(
        "Darstellung: Überschrift, fett, kursiv, Link, Unterstreichung, Listen, Zitat, Bild, Rechtschreib-Welle",
        "gezeichnet (Bild 1-darstellung)",
    );

    // Klick → Position: an Cursorpunkten klicken, Treffer muss dieselbe Position ergeben.
    let lines = app.laid()[8].h / (editor::BODY * 1.45);
    let targets = [
        app.at(1, 0),
        app.at(1, 5),
        app.at(1, 20),
        app.at(1, app.doc.len(1)),
        app.at(8, 3),
        app.at(8, 120),
        app.at(8, 200),
        app.at(3, 8),
    ];
    let mut ok = 0;
    for t in targets {
        let at = app.point(t);
        app.click(at);
        if app.doc.head == t {
            ok += 1;
        } else {
            println!("  Klick {t:?} → {:?}", app.doc.head);
        }
    }
    r.row(
        "Klick setzt den Cursor (Treffer über cosmic-text `Buffer::hit`, auch in umbrochenen Zeilen)",
        format!("{ok}/{} Positionen exakt; Absatz 8 hat {lines:.0} Zeilen", targets.len()),
    );
    assert_eq!(ok, targets.len());

    // Tippen übernimmt den Stil links vom Cursor.
    let at = app.point(Pos::new(1, 12 + 5));
    app.click(at);
    app.step(|ui| {
        ui.typewrite("X");
    });
    let st = run_text(&app, 1, "dankeX").expect("eingefügt");
    r.row(
        "Tippen übernimmt den Stil (in fettem Text: fett)",
        format!("fett = {}", st.bold),
    );
    assert!(st.bold);
    app.named(Named::Backspace, Modifiers::empty());
    assert!(run_text(&app, 1, "danke für").is_some());

    // Wort wählen mit Strg+Umschalt+Rechts, Strg+B an und aus.
    app.click(app.point(Pos::new(1, 0)));
    app.named(Named::ArrowRight, Modifiers::CTRL | Modifiers::SHIFT);
    let sel = app.doc.selected_text();
    app.ctrl("b");
    let on = run_text(&app, 1, "Hallo").map(|s| s.bold).unwrap_or(false);
    app.ctrl("b");
    let off = !run_text(&app, 1, "Hallo").map(|s| s.bold).unwrap_or(true);
    r.row(
        "Strg+Umschalt+Rechts wählt ein Wort, Strg+B formatiert und hebt wieder auf",
        format!("Auswahl „{sel}“, fett an: {on}, wieder aus: {off}"),
    );
    assert!(sel == "Hallo" && on && off);
    app.snap("2-auswahl");

    // Hoch/Runter über weiche Umbrüche und Blockgrenzen, Bild wird übersprungen.
    app.click(app.point(app.at(8, 30)));
    let x0 = app.point(app.doc.head).x;
    let mut path = vec![app.doc.head];
    let mut dx: f32 = 0.0;
    for _ in 0..3 {
        app.named(Named::ArrowDown, Modifiers::empty());
        path.push(app.doc.head);
        if app.doc.head.block == 8 {
            dx = dx.max((app.point(app.doc.head).x - x0).abs());
        }
    }
    let down_to_next = app.doc.blocks.len() > 9 && path.iter().any(|p| p.block == 9);
    app.click(app.point(app.at(8, 30)));
    app.named(Named::ArrowUp, Modifiers::empty());
    let up = app.doc.head;
    r.row(
        "Pfeil runter/hoch: nächste sichtbare Zeile mit gleicher x-Lage, dann nächster Block; Bild übersprungen",
        format!(
            "Weg {:?}; größte x-Abweichung {dx:.1} px; nach unten in Block 9: {down_to_next}; hoch aus Block 8 Zeile 1 → Block {} (Zitat)",
            path.iter().map(|p| (p.block, p.offset)).collect::<Vec<_>>(),
            up.block
        ),
    );
    assert!(down_to_next && up.block == 6 && dx < 9.0);

    // Pos1/Ende auf der sichtbaren Zeile.
    app.click(app.point(app.at(8, 120)));
    app.named(Named::End, Modifiers::empty());
    let end = app.doc.head;
    app.named(Named::Home, Modifiers::empty());
    let home = app.doc.head;
    let line = &LONG[home.offset..end.offset];
    r.row(
        "Pos1/Ende: Anfang und Ende der sichtbaren Zeile (nicht des Absatzes)",
        format!(
            "Zeile „{}…{}“",
            &line[..12],
            &line[line.len().saturating_sub(10)..]
        ),
    );
    assert!(home.offset > 0 && end.offset < LONG.len() && !line.ends_with(' '));

    // Enter/Backspace in Listen.
    let blocks = app.doc.blocks.len();
    app.click(app.point(Pos::new(2, app.doc.len(2))));
    app.named(Named::Enter, Modifiers::empty());
    let new_bullet = matches!(
        app.doc.blocks[3].content,
        Content::Text {
            kind: Kind::Bullet,
            ..
        }
    );
    app.named(Named::Enter, Modifiers::empty());
    let ended = matches!(
        app.doc.blocks[3].content,
        Content::Text {
            kind: Kind::Paragraph,
            ..
        }
    );
    app.named(Named::Backspace, Modifiers::empty());
    let merged = app.doc.blocks.len() == blocks && app.doc.head == Pos::new(2, app.doc.len(2));
    r.row(
        "Enter in Liste: neuer Punkt; Enter im leeren Punkt beendet die Liste; Backspace verbindet",
        format!("neuer Punkt {new_bullet}, Liste beendet {ended}, wieder verbunden {merged}"),
    );
    assert!(new_bullet && ended && merged);

    // Auswahl mit der Maus über Blöcke, dann löschen.
    app.drag(app.point(Pos::new(2, 3)), app.point(Pos::new(4, 4)));
    let across = app.doc.selected_text();
    app.snap("3-auswahl-bloecke");
    app.named(Named::Backspace, Modifiers::empty());
    let joined = app.doc.text(2);
    r.row(
        "Ziehen wählt über Blöcke (Hervorhebung je Zeile), Backspace löscht und verbindet",
        format!("gewählt {:?} → Block 2 „{joined}“", across),
    );
    assert_eq!(joined, "Getge bis Freitag");
    app.ctrl("z");
    assert_eq!(app.doc.text(2), "Getränke und Essen");

    // IME.
    app.click(app.point(Pos::new(9, 0)));
    app.step(|ui| {
        ui.simulate([Event::InputMethod(
            iced::advanced::input_method::Event::Preedit("´".into(), None),
        )]);
    });
    let pre = app.doc.preedit.clone();
    app.step(|ui| {
        ui.simulate([
            Event::InputMethod(iced::advanced::input_method::Event::Commit("É".into())),
            Event::Window(iced::window::Event::RedrawRequested(Instant::now())),
        ]);
    });
    r.row(
        "IME: Vorschau (Preedit) und Übernahme (Commit); Position für das Kandidatenfenster per `request_input_method`",
        format!(
            "Preedit {:?}, danach „{}…“, Preedit leer {}; Lage des Kandidatenfensters nur am echten Fenster prüfbar",
            pre,
            &app.doc.text(9)[..3],
            app.doc.preedit.is_none()
        ),
    );
    assert!(pre.is_some() && app.doc.text(9).starts_with('É') && app.doc.preedit.is_none());
    app.ctrl("z");

    // Bild anfassen und am Griff ziehen.
    let laid = app.laid();
    let img = &laid[7];
    let centre = Point::new(PAD + img.x + img.w / 2.0, PAD + img.y + img.h / 2.0);
    app.click(centre);
    let selected = app.doc.selection() == (Pos::new(7, 0), Pos::new(7, 1));
    let grip = Point::new(PAD + img.x + img.w - 2.0, PAD + img.y + img.h - 2.0);
    app.drag(grip, Point::new(grip.x + 80.0, grip.y + 10.0));
    let laid2 = app.laid();
    app.snap("4-bild-gross");
    let html = app.doc.to_html();
    r.row(
        "Bild: Klick wählt es (Rahmen + Griff), Ziehen am Griff ändert die Breite, Seitenverhältnis bleibt",
        format!(
            "gewählt {selected}; {:.0}×{:.0} → {:.0}×{:.0}; HTML width=\"{}\"",
            img.w,
            img.h,
            laid2[7].w,
            laid2[7].h,
            laid2[7].w
        ),
    );
    assert!(selected && (laid2[7].w - 320.0).abs() < 1.0 && (laid2[7].h - 200.0).abs() < 1.0);
    assert!(html.contains("width=\"320\""));

    // Rückgängig/Wiederholen fasst das Ziehen zusammen.
    app.ctrl("z");
    let back = app.laid()[7].w;
    app.ctrl("y");
    let again = app.laid()[7].w;
    r.row(
        "Rückgängig/Wiederholen (Schnappschüsse; ein Ziehen = ein Schritt)",
        format!("Breite nach Strg+Z {back:.0}, nach Strg+Y {again:.0}"),
    );
    assert!((back - 240.0).abs() < 1.0 && (again - 320.0).abs() < 1.0);

    // Kopieren.
    app.ctrl("a");
    let copied = app.step(|ui| {
        ui.simulate([Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Character("c".into()),
            modified_key: Key::Character("c".into()),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::CTRL,
            text: None,
            repeat: false,
        })]);
    });
    let text = copied.iter().find_map(|a| match a {
        Action::Copied(t) => Some(t.clone()),
        _ => None,
    });
    r.row(
        "Strg+C: Text der Auswahl in die Zwischenablage (Iced 0.14: nur Text, kein HTML/Bild)",
        format!(
            "{} Zeichen, beginnt mit „{}“",
            text.as_deref().map(str::len).unwrap_or(0),
            text.as_deref()
                .map(|t| t.chars().take(10).collect::<String>())
                .unwrap_or_default()
        ),
    );
    assert!(text.is_some_and(|t| t.starts_with("Angebot")));

    // Leistung: lange Mail.
    let mut contents = Vec::new();
    for i in 0..2000 {
        contents.push(text_block(
            if i % 10 == 0 { Kind::Bullet } else { Kind::Paragraph },
            &[
                ("Absatz mit etwas Text, ", s()),
                ("fett in der Mitte", bold()),
                (", und noch ein ganzer Satz dahinter, damit die Zeile umbricht, wie in echten Mails, die lang werden können.", s()),
            ],
        ));
    }
    let mut big = App {
        doc: Doc::new(contents),
        images: Vec::new(),
        misspelled: Vec::new(),
    };
    let mut cache = Cache::default();
    let t = Instant::now();
    let laid = lay_out(&big.doc, W - 2.0 * PAD, &mut cache);
    let full = t.elapsed();
    big.doc.move_to(Pos::new(1500, 10), false);
    big.doc.insert("x");
    let before = cache.built;
    let t = Instant::now();
    let _ = lay_out(&big.doc, W - 2.0 * PAD, &mut cache);
    let one = t.elapsed();
    let rebuilt = cache.built - before;
    let t = Instant::now();
    let _ = lay_out(&big.doc, W - 2.0 * PAD - 40.0, &mut cache);
    let resize = t.elapsed();
    let t = Instant::now();
    {
        let view = scrollable(Editor::new(&big.doc, &big.images, &big.misspelled, |a| a));
        let mut ui = Simulator::with_size(Settings::default(), Size::new(W, H), view);
        let _ = ui.snapshot(&Theme::Light);
    }
    let frame = t.elapsed();
    r.row(
        "Leistung: 2000 Absätze (≈ 300 kB Text)",
        format!(
            "erstes Auslegen {:.0} ms ({} Blöcke, {:.0} px hoch); nach einem Tastendruck {:.2} ms ({} Absatz neu); Breite ändern {:.0} ms; Aufbau + Bild (sichtbarer Ausschnitt) {:.0} ms",
            full.as_secs_f64() * 1000.0,
            laid.len(),
            laid.last().map(|l| l.y + l.h).unwrap_or(0.0),
            one.as_secs_f64() * 1000.0,
            rebuilt,
            resize.as_secs_f64() * 1000.0,
            frame.as_secs_f64() * 1000.0,
        ),
    );
    assert_eq!(rebuilt, 1);

    let mut app = sample();
    app.doc.move_to(Pos::new(4, 0), false);
    println!(
        "\nHTML:\n{}\n\nText:\n{}",
        app.doc.to_html(),
        app.doc.to_plain()
    );
    let _ = Flag::Strike;
    let _ = Action::SetKind(Kind::Quote);
    println!("\n{} Prüfungen bestanden.", r.0.len());
}
