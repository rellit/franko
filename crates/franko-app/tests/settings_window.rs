//! Einstellungsfenster (0.9.1): Hilfe und „Über Franko“ unten in der Navigation, jede Seite in
//! voller Breite; Kontoname mit dem Stift ändern (F6).
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::time::Instant;

use franko_app::app::{
    AboutMsg, BootConfig, Franko, Message, SETTINGS_WINDOW_SIZE, SystemMsg, WindowKind,
};
use franko_app::help::Topic;
use franko_app::theme::Tokens;
use franko_app::ui::settings_window::{self, Page};
use franko_app::ui::system_pages;
use franko_core::settings::Settings;
use iced::keyboard::{Key, Modifiers, key::Named};
use iced::{widget, window};
use iced_test::{Simulator, selector};

fn franko() -> Franko {
    let mut settings = Settings::default();
    let mut account = common::account(1);
    account.display_name = "Privat".into();
    settings.upsert_account(account);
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

fn simulator(app: &Franko, page: Page) -> Simulator<'_, Message> {
    let tokens = Tokens::bundled().unwrap();
    Simulator::with_size(
        franko_app::iced_settings(&tokens),
        SETTINGS_WINDOW_SIZE,
        settings_window::view(app.ui(), &app.settings, page, Default::default()),
    )
}

#[test]
fn help_and_about_sit_at_the_bottom_below_the_accounts() {
    let app = franko();
    let mut ui = simulator(&app, Page::Appearance);
    let folders = ui
        .find("Sonderordner")
        .expect("Konto in der Navigation")
        .bounds();
    let help = ui.find("Hilfe").expect("Hilfe").bounds();
    let about = ui.find("Über Franko").expect("Über Franko").bounds();
    assert!(
        help.y > folders.y + folders.height,
        "{help:?} unter {folders:?}"
    );
    assert!(about.y > help.y, "{about:?} unter {help:?}");
    // Unten bündig: zwischen „Über Franko“ und dem Fensterrand nur noch der Innenabstand.
    let bottom = SETTINGS_WINDOW_SIZE.height - (about.y + about.height);
    assert!(bottom < 40.0, "Abstand zum unteren Rand: {bottom}");
}

#[test]
fn help_opens_the_current_page_and_about_the_about_window() {
    let app = franko();
    let mut ui = simulator(&app, Page::Reading);
    ui.click("Hilfe").unwrap();
    ui.click("Über Franko").unwrap();
    let messages: Vec<Message> = ui.into_messages().collect();
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, Message::Help(Topic::Settings(Page::Reading)))),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, Message::About(AboutMsg::Open))),
        "{messages:?}"
    );
}

/// Der längste Eintrag der Navigation bleibt einzeilig in seiner Zeile, auch gewählt (fett).
#[test]
fn navigation_labels_stay_inside_their_row() {
    let app = franko();
    for page in [Page::Appearance, Page::Keys] {
        let mut ui = simulator(&app, page);
        common::save_snapshot(&app, &mut ui, &format!("einstellungen-{page:?}"));
        let one_line = ui.find("Lesen").expect("Lesen").bounds().height;
        let label = ui
            .find("Schlüssel & Zertifikate")
            .expect("Eintrag")
            .bounds();
        assert_eq!(label.height, one_line, "{page:?}: einzeilig");
        // Rechts: Rand der Navigation und Innenabstand der Zeile.
        assert!(
            label.x + label.width <= settings_window::NAV_WIDTH - 16.0,
            "{page:?}: {label:?}"
        );
    }
}

#[test]
fn every_page_uses_the_full_width() {
    let app = franko();
    // Navigation und die Trennlinie.
    let width = SETTINGS_WINDOW_SIZE.width - settings_window::NAV_WIDTH - 1.0;
    for page in Page::FIXED
        .into_iter()
        .chain([Page::Account(0), Page::Folders(0)])
    {
        let mut ui = simulator(&app, page);
        let content = ui
            .find(widget::Id::new(settings_window::PAGE))
            .unwrap_or_else(|_| panic!("Seite {page:?}"))
            .bounds();
        assert_eq!(content.width, width, "{page:?}");
    }
}

/// F3: Der Reiter „Info“ von „Über Franko“ nennt oben Version, Build-Datum und Commit.
#[test]
fn about_info_tab_shows_version_build_and_commit() {
    use franko_app::about;
    use franko_app::ui::about_window;
    let app = franko();
    assert_eq!(app.about.tab, franko_app::app::AboutTab::Info);
    let tokens = Tokens::bundled().unwrap();
    let mut ui = Simulator::with_size(
        franko_app::iced_settings(&tokens),
        (1000.0, 760.0),
        about_window::view(app.ui(), &app.about),
    );
    let version = match about::BUILD_TAG {
        Some(tag) => format!("{} ({tag})", about::VERSION),
        None => about::VERSION.to_owned(),
    };
    for (label, value) in [
        (about_window::FACT_VERSION, version.as_str()),
        (about_window::FACT_BUILD, about::BUILD_DATE),
        (about_window::FACT_COMMIT, about::COMMIT),
    ] {
        let label = ui.find(label).unwrap_or_else(|_| panic!("„{label}“"));
        let value = ui
            .find(value)
            .unwrap_or_else(|_| panic!("Wert „{value}“"))
            .bounds();
        let label = label.bounds();
        assert!(
            (label.center().y - value.center().y).abs() < 1.0 && value.x > label.x,
            "{label:?} / {value:?}: Wert in derselben Zeile"
        );
    }
}

/// Ein Fenster der App, wie es dasteht (mit dem Zustand der App, nicht nur den Einstellungen).
fn window_ui(app: &Franko, window: window::Id) -> Simulator<'_, Message> {
    let tokens = Tokens::bundled().unwrap();
    Simulator::with_size(
        franko_app::iced_settings(&tokens),
        SETTINGS_WINDOW_SIZE,
        app.view(window),
    )
}

/// F6: Der Stift neben dem Namen auf der Seite „Konto“ öffnet ein Feld; Enter übernimmt, leer
/// geht nicht, Esc verwirft. Die Navigation zeigt den neuen Namen sofort.
#[test]
fn account_name_is_renamed_with_the_pencil() {
    let mut app = franko();
    let settings = window::Id::unique();
    let _ = app.update(Message::WindowOpened(settings, WindowKind::Settings));
    let _ = app.update(Message::SettingsPage(Page::Account(0)));
    let id = app.settings.accounts[0].id.clone();
    let name = |app: &Franko| app.settings.accounts[0].display_name.clone();
    let field_open = |app: &Franko| {
        window_ui(app, settings)
            .find(selector::id(system_pages::RENAME_INPUT))
            .is_ok()
    };
    assert!(!field_open(&app));

    // Stift → Feld mit dem Namen.
    {
        let mut ui = window_ui(&app, settings);
        ui.click(selector::id(system_pages::RENAME_BUTTON)).unwrap();
        let messages: Vec<Message> = ui.into_messages().collect();
        assert!(
            matches!(&messages[..], [Message::System(SystemMsg::RenameStart(a))] if *a == id),
            "{messages:?}"
        );
    }
    let _ = app.update(Message::System(SystemMsg::RenameStart(id.clone())));
    assert!(field_open(&app));

    // Leer bzw. nur Leerzeichen: bleibt offen, nichts geändert.
    let _ = app.update(Message::System(SystemMsg::RenameInput("   ".into())));
    let _ = app.update(Message::System(SystemMsg::RenameSave));
    assert_eq!(name(&app), "Privat");
    assert!(field_open(&app));

    // Neuer Name, Enter im Feld: übernommen (ohne Leerzeichen außen).
    let _ = app.update(Message::System(SystemMsg::RenameInput("  Familie ".into())));
    {
        let mut ui = window_ui(&app, settings);
        ui.click(selector::id(system_pages::RENAME_INPUT)).unwrap();
        ui.tap_key(Named::Enter);
        let messages: Vec<Message> = ui.into_messages().collect();
        assert!(
            messages
                .iter()
                .any(|m| matches!(m, Message::System(SystemMsg::RenameSave))),
            "{messages:?}"
        );
    }
    let _ = app.update(Message::System(SystemMsg::RenameSave));
    assert_eq!(name(&app), "Familie");
    assert!(!field_open(&app));
    {
        let mut ui = window_ui(&app, settings);
        assert!(ui.find("Familie").is_ok(), "Überschrift und Navigation");
        assert!(ui.find("Privat").is_err());
    }

    // Esc verwirft.
    let _ = app.update(Message::System(SystemMsg::RenameStart(id)));
    let _ = app.update(Message::System(SystemMsg::RenameInput("Anders".into())));
    let _ = app.update(Message::Key(
        settings,
        Key::Named(Named::Escape),
        Modifiers::default(),
    ));
    assert_eq!(name(&app), "Familie");
    assert!(!field_open(&app));
}

/// Größe, Lage und „maximiert“ des Hauptfensters landen in `settings.toml`; maximiert bleiben
/// die Maße des normalen Fensters stehen.
#[test]
fn main_window_geometry_is_remembered() {
    use franko_core::settings::MainWindow;
    use iced::{Point, Size};
    let dir = std::env::temp_dir().join(format!("franko-fenster-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.toml");
    let mut app = Franko::new(BootConfig {
        tokens: Tokens::bundled().unwrap(),
        settings: Settings::default(),
        settings_path: Some(path.clone()),
        started: Instant::now(),
        startup_probe: false,
        locale: Some("de-DE".into()),
        secrets: None,
        cache: franko_app::sync::CacheLocation::Off,
    })
    .unwrap();
    let main = window::Id::unique();
    let other = window::Id::unique();
    let _ = app.update(Message::WindowOpened(main, WindowKind::Main));
    let _ = app.update(Message::WindowOpened(other, WindowKind::Settings));

    // Größe und Lage; die Einstellungen zählen nicht, ebenso wenig ein minimiertes Fenster.
    let _ = app.update(Message::Resized(main, Size::new(1200.0, 800.0)));
    let _ = app.update(Message::Moved(main, Point::new(-300.0, 40.0)));
    let _ = app.update(Message::Moved(main, Point::new(-32000.0, -32000.0)));
    let _ = app.update(Message::Moved(other, Point::new(5.0, 5.0)));
    let _ = app.update(Message::Resized(other, Size::new(700.0, 600.0)));
    let _ = app.update(Message::WindowMaximized(other, false));
    let _ = app.update(Message::WindowMaximized(main, false));
    let normal = MainWindow {
        width: 1200,
        height: 800,
        x: Some(-300),
        y: Some(40),
        maximized: false,
    };
    assert_eq!(app.settings.window, Some(normal));

    // Maximiert: nur der Zustand ändert sich.
    let _ = app.update(Message::Moved(main, Point::new(0.0, 0.0)));
    let _ = app.update(Message::Resized(main, Size::new(2560.0, 1440.0)));
    let _ = app.update(Message::WindowMaximized(main, true));
    let _ = app.update(Message::WindowClosed(main));
    let saved = franko_app::settings_file::load(&path).settings.window;
    assert_eq!(
        saved,
        Some(MainWindow {
            maximized: true,
            ..normal
        })
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
