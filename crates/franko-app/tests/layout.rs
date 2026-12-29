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

fn franko_with(settings: Settings, path: Option<std::path::PathBuf>) -> Franko {
    Franko::new(BootConfig {
        tokens: Tokens::bundled().unwrap(),
        settings,
        settings_path: path,
        started: Instant::now(),
        startup_probe: false,
        locale: Some("de-DE".into()),
        secrets: None,
        cache: franko_app::sync::CacheLocation::Off,
    })
    .unwrap()
}

/// Abnahmekriterium M14: Alle Layout-Kombinationen (Ordnerleiste × Liste/Vorschau) rendern ihre
/// Bereiche an der richtigen Stelle. Mit `FRANKO_SNAPSHOT_DIR` entstehen Bilder zum Ansehen.
#[test]
fn every_layout_combination_places_its_areas() {
    use franko_core::layout::{FolderPane, ReadingPane};
    let tokens = Tokens::bundled().unwrap();
    let (w, h) = (1440.0, 900.0);
    for folders in FolderPane::ALL {
        for reading in ReadingPane::ALL {
            let mut settings = Settings::default();
            settings.appearance.color_scheme = ColorScheme::Light;
            settings.appearance.folder_pane = folders;
            settings.appearance.reading_pane = reading;
            let app = franko_with(settings, None);
            let mut ui = simulator(&app);
            let case = format!("{folders:?}/{reading:?}");
            let find = |ui: &mut Simulator<'_, Message>, id: &'static str| {
                ui.find(widget::Id::new(id)).ok().map(|t| t.bounds())
            };
            let toolbar = find(&mut ui, ids::TOOLBAR).expect("Aktionsleiste");
            let list = find(&mut ui, ids::LIST).expect("Liste");
            let pane = find(&mut ui, ids::FOLDER_PANE);
            let preview = find(&mut ui, ids::PREVIEW);

            // Ordnerleiste.
            match folders {
                FolderPane::Left => {
                    let pane = pane.expect(&case);
                    assert_eq!(pane.x, 0.0, "{case}");
                    assert!(toolbar.x >= pane.width, "{case}: Leiste rechts der Ordner");
                    assert!(list.x > pane.x + pane.width - 1.0, "{case}");
                }
                FolderPane::Right => {
                    let pane = pane.expect(&case);
                    assert!(
                        (pane.x + pane.width - w).abs() < 0.5,
                        "{case}: rechts bündig"
                    );
                    assert_eq!(pane.width, tokens.size.sidebar_width, "{case}");
                    assert!(
                        pane.y >= toolbar.y + toolbar.height,
                        "{case}: unter der Leiste"
                    );
                    assert_eq!(toolbar.x, 0.0, "{case}: Leiste über die ganze Breite");
                    assert!((toolbar.width - w).abs() < 0.5, "{case}");
                    assert_eq!(list.x, 0.0, "{case}");
                    assert!(list.x + list.width <= pane.x, "{case}");
                }
                FolderPane::Hidden => {
                    assert!(pane.is_none(), "{case}: keine Ordnerleiste");
                    assert_eq!(toolbar.x, 0.0, "{case}");
                    assert_eq!(list.x, 0.0, "{case}");
                }
            }
            // Rechte Kante des Bereichs für Liste und Vorschau.
            let right = match folders {
                FolderPane::Right => w - tokens.size.sidebar_width - 1.0,
                _ => w,
            };

            // Liste und Vorschau.
            assert!(list.y >= toolbar.y + toolbar.height, "{case}");
            match reading {
                ReadingPane::Beside => {
                    let preview = preview.expect(&case);
                    assert_eq!(list.width, tokens.size.list_width, "{case}");
                    assert!(preview.x >= list.x + list.width, "{case}");
                    assert!((preview.x + preview.width - right).abs() < 0.5, "{case}");
                    assert_eq!(preview.y, list.y, "{case}");
                }
                ReadingPane::Below => {
                    let preview = preview.expect(&case);
                    assert_eq!(list.height, tokens.size.list_height, "{case}");
                    assert!((list.x + list.width - right).abs() < 0.5, "{case}");
                    assert!(preview.y >= list.y + list.height, "{case}: darunter");
                    assert_eq!(preview.x, list.x, "{case}");
                    assert_eq!(preview.width, list.width, "{case}");
                    let status_top = h - tokens.size.status_bar_height;
                    assert!(
                        (preview.y + preview.height - (status_top - 1.0)).abs() < 0.5,
                        "{case}: bis zur Statusleiste"
                    );
                }
                ReadingPane::Off => {
                    assert!(preview.is_none(), "{case}: keine Vorschau");
                    assert!((list.x + list.width - right).abs() < 0.5, "{case}");
                }
            }
            // Einzeilige Liste (Standard außer bei „nebeneinander“) zeigt Spaltenköpfe.
            let heads = ui.find("Absender").is_ok() && ui.find("Datum").is_ok();
            assert_eq!(
                heads,
                reading != ReadingPane::Beside,
                "{case}: Spaltenköpfe"
            );

            if let Some(dir) = std::env::var_os("FRANKO_SNAPSHOT_DIR") {
                let snapshot = ui.snapshot(&app.ui().p.iced_theme()).unwrap();
                write_png(
                    &snapshot,
                    std::path::Path::new(&dir),
                    &format!("layout-{folders:?}-{reading:?}").to_lowercase(),
                );
            }
        }
    }
}

/// Layout-Einstellungen bleiben nach einem Neustart erhalten.
#[test]
fn layout_survives_a_restart() {
    use franko_app::app::LayoutMsg;
    use franko_core::layout::{AccountGap, Column, Density, FolderPane, ListRows, ReadingPane};
    let dir = std::env::temp_dir().join(format!("franko-layout-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.toml");
    let _ = std::fs::remove_file(&path);

    let mut app = franko_with(Settings::default(), Some(path.clone()));
    for msg in [
        LayoutMsg::FolderPane(FolderPane::Right),
        LayoutMsg::ReadingPane(ReadingPane::Below),
        LayoutMsg::ListRows(ListRows::OneLine),
        LayoutMsg::Density(Density::Compact),
        LayoutMsg::AccountGap(AccountGap::Medium),
        LayoutMsg::ToggleColumn(Column::Size),
    ] {
        let _ = app.update(Message::Layout(msg));
    }
    let tokens = Tokens::bundled().unwrap();
    assert_eq!(app.row_height(), tokens.size.list_row_one_line_compact);

    let loaded = franko_app::settings_file::load(&path);
    let again = franko_with(loaded.settings, Some(path.clone()));
    let a = &again.settings.appearance;
    assert_eq!(a.folder_pane, FolderPane::Right);
    assert_eq!(a.reading_pane, ReadingPane::Below);
    assert_eq!(a.list_rows, ListRows::OneLine);
    assert_eq!(a.density, Density::Compact);
    assert_eq!(a.account_gap, AccountGap::Medium);
    assert!(a.columns.shows(Column::Size));
    assert_eq!(again.row_height(), tokens.size.list_row_one_line_compact);

    // F9 blendet die Ordnerleiste aus und auf derselben Seite wieder ein.
    let mut again = again;
    let _ = again.update(Message::Layout(LayoutMsg::ToggleFolderPane));
    assert_eq!(again.settings.appearance.folder_pane, FolderPane::Hidden);
    let _ = again.update(Message::Layout(LayoutMsg::ToggleFolderPane));
    assert_eq!(again.settings.appearance.folder_pane, FolderPane::Right);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Zieht eine Trennlinie von `at` nach `to` und liefert die Nachrichten.
fn drag(app: &Franko, at: iced::Point, to: iced::Point) -> Vec<Message> {
    use iced::mouse::{Button, Event as Mouse};
    let mut ui = simulator(app);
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

fn bounds_of(app: &Franko, id: &'static str) -> iced::Rectangle {
    simulator(app).find(widget::Id::new(id)).unwrap().bounds()
}

/// Rechts stehende Ordnerleiste: Ihre Linie links lässt sich ziehen (nach links = breiter).
/// Untereinander: Die Linie unter der Liste ändert deren Höhe.
#[test]
fn right_folders_and_stacked_list_resize() {
    use franko_app::ui::resizable::PaneEdge;
    use franko_core::layout::{FolderPane, ReadingPane};
    let tokens = Tokens::bundled().unwrap();
    let mut settings = Settings::default();
    settings.appearance.folder_pane = FolderPane::Right;
    settings.appearance.reading_pane = ReadingPane::Below;
    let mut app = franko_with(settings, None);

    let pane = bounds_of(&app, ids::FOLDER_PANE);
    let at = iced::Point::new(pane.x + 2.0, pane.y + 200.0);
    let messages = drag(&app, at, iced::Point::new(at.x - 50.0, at.y));
    assert!(
        messages.iter().all(|m| matches!(
            m,
            Message::PaneWidth(PaneEdge::Folders, _) | Message::PaneWidthDone
        )),
        "nur die Breite: {messages:?}"
    );
    for m in messages {
        let _ = app.update(m);
    }
    let wider = tokens.size.sidebar_width + 50.0;
    assert_eq!(app.settings.appearance.folder_width, Some(wider as u32));
    assert_eq!(bounds_of(&app, ids::FOLDER_PANE).width, wider);

    let list = bounds_of(&app, ids::LIST);
    let at = iced::Point::new(list.x + 200.0, list.y + list.height);
    let messages = drag(&app, at, iced::Point::new(at.x, at.y + 80.0));
    assert!(
        messages.iter().all(|m| matches!(
            m,
            Message::PaneWidth(PaneEdge::ListHeight, _) | Message::PaneWidthDone
        )),
        "nur die Höhe: {messages:?}"
    );
    for m in messages {
        let _ = app.update(m);
    }
    let taller = tokens.size.list_height + 80.0;
    assert_eq!(app.settings.appearance.list_height, Some(taller as u32));
    assert_eq!(bounds_of(&app, ids::LIST).height, taller);
}

/// Spaltenköpfe: Klick sortiert, Ziehen auf einen anderen Kopf verschiebt, Rechtsklick öffnet
/// das Menü zum Ein- und Ausblenden.
#[test]
fn column_headers_sort_move_and_toggle() {
    use franko_app::app::LayoutMsg;
    use franko_core::layout::{Column, ListRows};
    use franko_store::SortKey;
    use iced::mouse::{Button, Event as Mouse};
    let mut settings = Settings::default();
    settings.appearance.list_rows = ListRows::OneLine;
    let mut app = franko_with(settings, None);

    let click = |app: &Franko, from: &str, to: &str, button: Button| -> Vec<Message> {
        let mut ui = simulator(app);
        let a = ui.find(from).unwrap().bounds().center();
        let b = ui.find(to).unwrap().bounds().center();
        ui.point_at(a);
        ui.simulate([
            iced::Event::Mouse(Mouse::CursorMoved { position: a }),
            iced::Event::Mouse(Mouse::ButtonPressed(button)),
        ]);
        ui.point_at(b);
        ui.simulate([
            iced::Event::Mouse(Mouse::CursorMoved { position: b }),
            iced::Event::Mouse(Mouse::ButtonReleased(button)),
        ]);
        ui.into_messages().collect()
    };
    let run = |app: &mut Franko, messages: Vec<Message>| {
        for m in messages {
            let _ = app.update(m);
        }
    };

    // Klick auf „Absender“ sortiert nach Absender.
    let messages = click(&app, "Absender", "Absender", Button::Left);
    run(&mut app, messages);
    assert_eq!(app.list.query.sort, SortKey::From);
    // „Datum“ auf „Absender“ ziehen: Datum steht vorn.
    let messages = click(&app, "Datum", "Absender", Button::Left);
    run(&mut app, messages);
    assert_eq!(
        app.settings.appearance.columns.visible(),
        [Column::Date, Column::From, Column::Subject]
    );
    assert_eq!(app.list.query.sort, SortKey::From, "Ziehen sortiert nicht");
    // Rechtsklick öffnet das Menü; „Größe“ blendet die Spalte ein.
    let messages = click(&app, "Betreff", "Betreff", Button::Right);
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, Message::Layout(LayoutMsg::ColumnMenu(true)))),
        "{messages:?}"
    );
    run(&mut app, messages);
    let mut ui = simulator(&app);
    ui.click("Größe").expect("Menüeintrag Größe");
    let messages: Vec<Message> = ui.into_messages().collect();
    run(&mut app, messages);
    assert!(app.settings.appearance.columns.shows(Column::Size));
}

/// 0.9.1: Das „…“-Menü geht am Knopf auf, auch wenn das Fenster breit ist und zwischen Knopf und
/// Suchfeld viel Platz bleibt (vorher stand es fest vor dem Suchfeld, weit rechts vom Knopf).
#[test]
fn overflow_menu_opens_at_its_button_in_any_width() {
    for width in [960.0, 1440.0, 2560.0] {
        let mut app = franko(ColorScheme::Light);
        app.main_width = width;
        let _ = app.update(Message::Action(franko_app::app::ActionMsg::Overflow(true)));
        let tokens = Tokens::bundled().unwrap();
        let mut ui = Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (width, 900.0),
            app.main_view(),
        );
        let more = ui
            .find(widget::Id::new(ids::MORE))
            .expect("Knopf „…“")
            .bounds();
        let keymap = franko_core::keys::Keymap::new(&app.settings.keys);
        let delete = match keymap.shortcut(franko_core::keys::Command::DeleteForever) {
            Some(key) => format!("Endgültig löschen ({key})"),
            None => "Endgültig löschen".to_owned(),
        };
        let entry = ui.find(delete.as_str()).expect("Eintrag im Menü").bounds();
        assert!(
            entry.y > more.y + more.height,
            "{width}: Menü unter dem Knopf: {entry:?} / {more:?}"
        );
        // Linksbündig am Knopf: Der Text beginnt hinter Rand, Innenabstand und Icon des Eintrags.
        assert!(
            (more.x..more.x + 60.0).contains(&entry.x),
            "{width}: Menü am Knopf: {entry:?} / {more:?}"
        );
        // F2: Hilfe, Tastenkürzel und „Über Franko“ stehen nur noch in den Einstellungen.
        for gone in ["Hilfe (F1)", "Tastenkürzel", "Über Franko"] {
            assert!(ui.find(gone).is_err(), "{width}: „{gone}“ nicht im Menü");
        }
    }
}

/// B5: Mit eigener Fensterleiste ist der ganze Kopf der Ordnerleiste ein Fenstergriff wie die
/// Aktionsleiste – auch die freie Fläche rechts neben „Franko“: Ziehen verschiebt das Fenster,
/// Doppelklick maximiert es.
#[test]
fn folder_pane_head_is_a_window_grip_across_its_width() {
    use franko_app::app::WindowKind;
    use franko_app::ui::window_bar::WindowCmd;
    use iced::mouse::{Button, Event as Mouse};
    let mut app = franko(ColorScheme::Light);
    assert!(!app.settings.appearance.system_titlebar, "eigene Leiste");
    let main = iced::window::Id::unique();
    let _ = app.update(Message::WindowOpened(main, WindowKind::Main));
    let mut ui = simulator(&app);
    let pane = ui
        .find(widget::Id::new(ids::FOLDER_PANE))
        .expect("Ordnerleiste")
        .bounds();
    let name = ui
        .find("Franko")
        .expect("Schriftzug")
        .visible_bounds()
        .unwrap();
    let at = iced::Point::new(pane.x + pane.width - 12.0, name.center().y);
    assert!(at.x > name.x + name.width + 40.0, "deutlich rechts davon");
    ui.point_at(at);
    let press = || {
        [
            iced::Event::Mouse(Mouse::ButtonPressed(Button::Left)),
            iced::Event::Mouse(Mouse::ButtonReleased(Button::Left)),
        ]
    };
    ui.simulate([iced::Event::Mouse(Mouse::CursorMoved { position: at })]);
    ui.simulate(press());
    ui.simulate(press());
    let messages: Vec<Message> = ui.into_messages().collect();
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, Message::Window(w, WindowCmd::Drag) if *w == main)),
        "Ziehen: {messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, Message::Window(w, WindowCmd::ToggleMaximize) if *w == main)),
        "Doppelklick: {messages:?}"
    );
}
