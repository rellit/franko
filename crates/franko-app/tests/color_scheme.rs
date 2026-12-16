//! M00: Das Farbschema des Systems gilt beim Start; der Schalter in den Einstellungen überschreibt es
//! und wird gespeichert.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Instant;

use franko_app::app::{BootConfig, Franko, Message};
use franko_app::theme::Tokens;
use franko_app::ui::settings_window;
use franko_core::settings::{ColorScheme, Mode, Settings};
use iced_test::Simulator;

fn temp_settings_path(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("franko-scheme-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("settings.toml")
}

fn franko(settings: Settings, path: Option<std::path::PathBuf>) -> Franko {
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

#[test]
fn system_scheme_is_used_until_overridden() {
    let path = temp_settings_path("override");
    let mut app = franko(Settings::default(), Some(path.clone()));

    // Vor der Antwort des Systems: hell.
    assert_eq!(app.mode(), Mode::Light);
    // Das System meldet dunkel (beim Start per system::theme()).
    let _ = app.update(Message::SystemTheme(iced::theme::Mode::Dark));
    assert_eq!(app.mode(), Mode::Dark);
    // Umschalten im System wird übernommen, solange „Wie das System“ gilt.
    let _ = app.update(Message::SystemTheme(iced::theme::Mode::Light));
    assert_eq!(app.mode(), Mode::Light);

    // Der Schalter überschreibt das System und landet in der Einstellungsdatei.
    let _ = app.update(Message::ColorSchemeSelected(ColorScheme::Dark));
    assert_eq!(app.mode(), Mode::Dark);
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("color-scheme = \"dark\""), "{saved}");
    assert!(saved.contains("version = 1"), "{saved}");

    // Neustart mit der gespeicherten Datei: dunkel, auch wenn das System hell meldet.
    let loaded = franko_app::settings_file::load(&path);
    let mut restarted = franko(loaded.settings, Some(path.clone()));
    let _ = restarted.update(Message::SystemTheme(iced::theme::Mode::Light));
    assert_eq!(restarted.mode(), Mode::Dark);

    // Zurück auf „Wie das System“.
    let _ = restarted.update(Message::ColorSchemeSelected(ColorScheme::System));
    assert_eq!(restarted.mode(), Mode::Light);
}

#[test]
fn settings_window_offers_the_three_schemes() {
    let tokens = Tokens::bundled().unwrap();
    let app = franko(Settings::default(), None);
    let mut ui = Simulator::with_size(
        franko_app::iced_settings(&tokens),
        (760.0, 520.0),
        settings_window::view(
            app.ui(),
            &app.settings,
            Default::default(),
            Default::default(),
        ),
    );
    if let Some(dir) = std::env::var_os("FRANKO_SNAPSHOT_DIR") {
        let snapshot = ui.snapshot(&app.ui().p.iced_theme()).unwrap();
        let path = std::path::Path::new(&dir).join("einstellungen.png");
        let _ = snapshot.matches_image(path);
    }
    for label in ["Wie das System", "Hell", "Dunkel"] {
        ui.find(label).unwrap_or_else(|_| panic!("Option {label}"));
    }
    ui.click("Dunkel").unwrap();
    let messages: Vec<Message> = ui.into_messages().collect();
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, Message::ColorSchemeSelected(ColorScheme::Dark))),
        "{messages:?}"
    );
}
