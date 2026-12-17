//! Headless-Tests des Hauptfensters (Iced-Simulator, ohne echtes Fenster).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::time::Instant;

use franko_app::app::{BootConfig, Franko, Message};
use franko_app::theme::Tokens;
use franko_app::ui::main_window::{EMPTY_LIST_TEXT, ids};
use franko_core::settings::{ColorScheme, Mode, Settings};
use iced::widget;
use iced_test::Simulator;

use common::{image_rgba, write_png};

fn franko(scheme: ColorScheme) -> Franko {
    let mut settings = Settings::default();
    settings.appearance.color_scheme = scheme;
    Franko::new(BootConfig {
        tokens: Tokens::bundled().unwrap(),
        settings,
        settings_path: None,
        started: Instant::now(),
        startup_probe: false,
        locale: Some("de-DE".into()),
        secrets: None,
        cache: franko_app::sync::CacheLocation::Off,
    })
    .unwrap()
}

fn simulator(app: &Franko) -> Simulator<'_, Message> {
    let tokens = Tokens::bundled().unwrap();
    Simulator::with_size(
        franko_app::iced_settings(&tokens),
        (1440.0, 900.0),
        app.main_view(),
    )
}

/// Abnahmekriterium M00 (headless): Ordnerleiste links, Aktionsleiste oben, Liste und Vorschau.
#[test]
fn main_window_has_the_three_areas_in_place() {
    let app = franko(ColorScheme::Light);
    let tokens = Tokens::bundled().unwrap();
    let mut ui = simulator(&app);

    let folders = ui
        .find(widget::Id::new(ids::FOLDER_PANE))
        .expect("Ordnerleiste")
        .bounds();
    let toolbar = ui
        .find(widget::Id::new(ids::TOOLBAR))
        .expect("Aktionsleiste")
        .bounds();
    let list = ui.find(widget::Id::new(ids::LIST)).expect("Liste").bounds();
    let preview = ui
        .find(widget::Id::new(ids::PREVIEW))
        .expect("Vorschau")
        .bounds();

    // Ordnerleiste: links, volle Höhe bis zur Statusleiste, Breite aus den Tokens.
    assert_eq!(folders.x, 0.0);
    assert_eq!(folders.width, tokens.size.sidebar_width);
    let status_top = 900.0 - tokens.size.status_bar_height;
    assert_eq!(
        folders.height,
        status_top - 1.0,
        "Trennlinie über der Statusleiste"
    );

    // Statusleiste unten über die ganze Breite; ohne Konten läuft nichts.
    let idle = ui
        .find(franko_app::status::IDLE)
        .expect("Statusleiste")
        .bounds();
    assert!(
        idle.y >= status_top && idle.y + idle.height <= 900.0,
        "{idle:?}"
    );

    // Aktionsleiste über Liste und Vorschau, rechts der Ordnerleiste.
    assert!(toolbar.x > folders.x + folders.width - 1.0);
    assert_eq!(toolbar.height, tokens.size.toolbar_height);
    assert!(list.y >= toolbar.y + toolbar.height);
    assert!(preview.y >= toolbar.y + toolbar.height);

    // Liste links von der Vorschau, Vorschau füllt den Rest.
    assert_eq!(list.width, tokens.size.list_width);
    assert!(preview.x >= list.x + list.width);
    assert!((preview.x + preview.width - 1440.0).abs() < 0.5);

    // Platzhalter-Inhalte sind da.
    ui.find(EMPTY_LIST_TEXT).expect("leere Liste");
    ui.find("Neu").expect("Knopf Neu");
    // „Gemeinsam“ erst ab zwei Konten.
    assert!(
        ui.find("GEMEINSAM").is_err(),
        "ohne zweites Konto kein Abschnitt Gemeinsam"
    );
}

/// Zieht die Trennlinie rechts des Bereichs `id` um `dx` und liefert die Nachrichten.
fn drag_edge(app: &Franko, id: &'static str, dx: f32) -> Vec<Message> {
    use iced::mouse::{Button, Event as Mouse};
    let mut ui = simulator(app);
    let b = ui.find(widget::Id::new(id)).unwrap().bounds();
    let at = iced::Point::new(b.x + b.width, b.y + 200.0);
    let to = iced::Point::new(at.x + dx, at.y);
    ui.point_at(at);
    ui.simulate([
        iced::Event::Mouse(Mouse::CursorMoved { position: at }),
        iced::Event::Mouse(Mouse::ButtonPressed(Button::Left)),
    ]);
    ui.point_at(to);
    ui.simulate([
        iced::Event::Mouse(Mouse::CursorMoved { position: to }),
        iced::Event::Mouse(Mouse::ButtonReleased(Button::Left)),
    ]);
    ui.into_messages().collect()
}

fn width_of(app: &Franko, id: &'static str) -> f32 {
    simulator(app)
        .find(widget::Id::new(id))
        .unwrap()
        .bounds()
        .width
}

/// Die Trennlinien rechts von Ordnerleiste und Liste lassen sich ziehen; Franko merkt sich die
/// Breite in den Grenzen. Der Druck auf die Linie wirkt nirgends sonst.
#[test]
fn dividers_resize_folders_and_list() {
    use franko_app::ui::resizable::{FOLDERS_MAX, LIST_MIN, PaneEdge};
    let mut app = franko(ColorScheme::Light);
    let tokens = Tokens::bundled().unwrap();

    let messages = drag_edge(&app, ids::FOLDER_PANE, 60.0);
    assert!(
        messages.iter().all(|m| matches!(
            m,
            Message::PaneWidth(PaneEdge::Folders, _) | Message::PaneWidthDone
        )),
        "nur die Breite"
    );
    assert!(matches!(messages.last(), Some(Message::PaneWidthDone)));
    for m in messages {
        let _ = app.update(m);
    }
    let wider = tokens.size.sidebar_width + 60.0;
    assert_eq!(app.settings.appearance.folder_width, Some(wider as u32));
    assert_eq!(width_of(&app, ids::FOLDER_PANE), wider);
    assert_eq!(
        width_of(&app, ids::LIST),
        tokens.size.list_width,
        "Liste bleibt"
    );

    // Über die Grenzen hinaus: Ordnerleiste höchstens FOLDERS_MAX, Liste mindestens LIST_MIN.
    for m in drag_edge(&app, ids::FOLDER_PANE, 2000.0) {
        let _ = app.update(m);
    }
    assert_eq!(
        app.settings.appearance.folder_width,
        Some(FOLDERS_MAX as u32)
    );
    for m in drag_edge(&app, ids::LIST, -2000.0) {
        let _ = app.update(m);
    }
    assert_eq!(app.settings.appearance.list_width, Some(LIST_MIN as u32));
    assert_eq!(width_of(&app, ids::LIST), LIST_MIN);
}

/// Hell/Dunkel: die Hintergrundfarbe im gerenderten Bild stammt aus den Tokens.
#[test]
fn rendered_colors_follow_the_tokens() {
    for (scheme, mode) in [
        (ColorScheme::Light, Mode::Light),
        (ColorScheme::Dark, Mode::Dark),
    ] {
        let app = franko(scheme);
        assert_eq!(app.mode(), mode);
        let palette = app.ui().p;
        let mut ui = simulator(&app);
        let snapshot = ui.snapshot(&palette.iced_theme()).unwrap();

        // Zum Ansehen: FRANKO_SNAPSHOT_DIR=… cargo test -p franko-app --test layout
        if let Some(dir) = std::env::var_os("FRANKO_SNAPSHOT_DIR") {
            write_png(
                &snapshot,
                std::path::Path::new(&dir),
                &format!("hauptfenster-{mode:?}"),
            );
        }

        // Pixel aus der Ordnerleiste (links unten) und der Vorschau (rechts unten).
        let dir = std::env::temp_dir().join(format!("franko-snap-{}", std::process::id()));
        let path = write_png(&snapshot, &dir, &format!("{mode:?}"));
        let image = image_rgba(&path);
        let px = |x: u32, y: u32| {
            let i = ((y * image.0 + x) * 4) as usize;
            [image.2[i], image.2[i + 1], image.2[i + 2]]
        };
        let (w, h) = (image.0, image.1);
        let rgb = |c: iced::Color| {
            let [r, g, b, _] = c.into_rgba8();
            [r, g, b]
        };
        // Skalierung (HiDPI) berücksichtigen: Koordinaten relativ zur Bildgröße.
        assert_eq!(
            px(w / 100, h * 3 / 4),
            rgb(palette.sidebar),
            "{mode:?} Ordnerleiste"
        );
        assert_eq!(
            px(w - w / 50, h - h / 20),
            rgb(palette.background),
            "{mode:?} Vorschau"
        );
    }
}
