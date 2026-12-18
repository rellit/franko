//! Einstellungsfenster (0.9.1): Hilfe und „Über Franko“ unten in der Navigation, jede Seite in
//! voller Breite.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::time::Instant;

use franko_app::app::{AboutMsg, BootConfig, Franko, Message, SETTINGS_WINDOW_SIZE};
use franko_app::help::Topic;
use franko_app::theme::Tokens;
use franko_app::ui::settings_window::{self, Page};
use franko_core::settings::Settings;
use iced::widget;
use iced_test::Simulator;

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

#[test]
fn every_page_uses_the_full_width() {
    let app = franko();
    // Navigation 220 px und die Trennlinie.
    let width = SETTINGS_WINDOW_SIZE.width - 221.0;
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
