//! Franko – Oberfläche (Iced), Fenster, Theme, Einstellungen.
//!
//! Die Binary `franko` ruft nur [`run`] auf; alles andere liegt in dieser Bibliothek, damit
//! Headless-Tests die Ansichten prüfen können.

pub mod about;
pub mod access;
pub mod actions;
pub mod app;
pub mod clipboard;
pub mod compose;
pub mod contacts_file;
pub mod crypto;
pub mod dates;
pub mod desktop;
pub mod drag;
pub mod folders;
pub mod graphics;
pub mod help;
pub mod icons;
pub mod instance;
pub mod logging;
pub mod paths;
pub mod reader;
pub mod settings_file;
pub mod status;
pub mod sync;
pub mod system_contacts;
pub mod theme;
pub mod ui;
pub mod updates;
pub mod wizard;

use std::time::Instant;

use anyhow::Context as _;

/// Inter (OFL-1.1), mitgeliefert. Die kursiven Schnitte sind statische Instanzen (400, 600) der
/// variablen Inter 4.001 Italic – für kursiven Text im WYSIWYG-Editor (M16).
pub const FONTS: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/Inter-Regular.ttf"),
    include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Inter-Italic.ttf"),
    include_bytes!("../assets/fonts/Inter-SemiBoldItalic.ttf"),
];

/// Iced-Einstellungen mit mitgelieferter Schrift und Basisgröße aus den Tokens.
pub fn iced_settings(tokens: &theme::Tokens) -> iced::Settings {
    iced::Settings {
        id: Some("franko".to_owned()),
        fonts: FONTS.iter().map(|f| (*f).into()).collect(),
        default_font: ui::style::INTER,
        default_text_size: tokens.typography.scale.mail_body.size.into(),
        ..iced::Settings::default()
    }
}

/// Startet Franko.
pub fn run(started: Instant) -> anyhow::Result<()> {
    // Nur Version ausgeben, ohne Fenster und Dateien (Pakettests in release.yml).
    if std::env::args_os().nth(1).is_some_and(|a| a == "--version") {
        use std::io::Write as _;
        // Unter Windows hat das Programm keine Konsole; dann geht die Ausgabe ins Leere.
        let _ = writeln!(
            std::io::stdout(),
            concat!("franko ", env!("CARGO_PKG_VERSION"))
        );
        return Ok(());
    }
    let paths = paths::AppPaths::detect().context("Verzeichnisse ermitteln")?;
    // Ein laufendes Franko öffnet den Link; dann ist hier nichts weiter zu tun.
    let link = instance::link(std::env::args_os().skip(1));
    if let Some(url) = &link
        && instance::hand_over(&paths.data_dir, url)
    {
        return Ok(());
    }
    let _log_guard = logging::init(&paths.log_dir());
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        config = %paths.config_dir.display(),
        data = %paths.data_dir.display(),
        "Franko startet"
    );

    let tokens = theme::Tokens::bundled().context("Design-Tokens laden")?;
    let settings_path = paths.settings_file();
    let loaded = settings_file::load(&settings_path);
    logging::set_level(loaded.settings.advanced.log_level);

    let config = app::BootConfig {
        tokens: tokens.clone(),
        settings: loaded.settings,
        settings_path: loaded.writable.then_some(settings_path),
        started,
        startup_probe: std::env::var_os("FRANKO_STARTUP_PROBE").is_some(),
        secrets: None,
        cache: sync::CacheLocation::Disk {
            data: paths.data_dir.clone(),
            cache: paths.cache_dir.clone(),
        },
        locale: std::env::var("FRANKO_LANG")
            .ok()
            .filter(|l| !l.is_empty())
            .or_else(sys_locale::get_locale),
    };
    // Prüft die Tokens einmal vorab, damit der Boot unten nicht scheitern kann.
    app::Franko::new(config.clone()).context("Theme aus Tokens erzeugen")?;

    let packaged = std::env::current_exe().is_ok_and(|exe| updates::from_package_manager(&exe));
    graphics::with_fallback(|| {
        iced::daemon(
            move || match app::Franko::new(config.clone()) {
                Ok(state) => state
                    .with_update_check(true)
                    .with_package_manager(packaged)
                    .with_flatpak(desktop::in_flatpak())
                    .with_reopen_to_raise(ui::window_bar::reopen_to_raise())
                    .with_desktop(true)
                    .with_mailto(link.as_deref())
                    .boot(),
                // Oben bereits geprüft; derselbe Aufruf kann hier nicht scheitern.
                Err(e) => unreachable!("Theme-Prüfung vor dem Start: {e}"),
            },
            app::Franko::update,
            app::Franko::view,
        )
        .title(app::Franko::title)
        .theme(app::Franko::theme)
        .style(app::Franko::style)
        .subscription(app::Franko::subscription)
        .settings(iced_settings(&tokens))
        .run()
        .context("Oberfläche")
    })?;
    desktop::clear_badge();
    Ok(())
}
