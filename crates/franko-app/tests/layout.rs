//! Headless-Tests des Hauptfensters (Iced-Simulator, ohne echtes Fenster).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Instant;

use franko_app::app::{BootConfig, Franko, Message};
use franko_app::theme::Tokens;
use franko_app::ui::main_window::{EMPTY_LIST_TEXT, ids};
use franko_core::settings::{ColorScheme, Mode, Settings};
use iced::widget;
use iced_test::Simulator;

fn franko(scheme: ColorScheme) -> Franko {
    let mut settings = Settings::default();
    settings.appearance.color_scheme = scheme;
    Franko::new(BootConfig {
        tokens: Tokens::bundled().unwrap(),
        settings,
        settings_path: None,
        started: Instant::now(),
        startup_probe: false,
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

    // Ordnerleiste: links, volle Höhe, Breite aus den Tokens.
    assert_eq!(folders.x, 0.0);
    assert_eq!(folders.width, tokens.size.sidebar_width);
    assert_eq!(folders.height, 900.0);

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
    ui.find("GEMEINSAM").expect("Abschnitt Gemeinsam");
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

/// Schreibt den Snapshot als PNG und gibt den Pfad zurück (der Simulator hängt den
/// Renderer-Namen an den Dateinamen an).
fn write_png(
    snapshot: &iced_test::simulator::Snapshot,
    dir: &std::path::Path,
    stem: &str,
) -> std::path::PathBuf {
    let find = || {
        std::fs::read_dir(dir).ok().and_then(|entries| {
            entries.filter_map(Result::ok).map(|e| e.path()).find(|p| {
                p.extension().is_some_and(|e| e == "png")
                    && p.file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| s.starts_with(&format!("{stem}-")))
            })
        })
    };
    if let Some(old) = find() {
        std::fs::remove_file(old).unwrap();
    }
    snapshot
        .matches_image(dir.join(format!("{stem}.png")))
        .unwrap();
    find().expect("Snapshot geschrieben")
}

/// Liest ein PNG (vom Simulator geschrieben) als RGBA.
fn image_rgba(path: &std::path::Path) -> (u32, u32, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}
