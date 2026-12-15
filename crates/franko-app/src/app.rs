//! Zustand, Nachrichten und Ablauf der Anwendung (Iced-Daemon mit mehreren Fenstern).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use franko_core::settings::{ColorScheme, Mode, Settings};
use iced::keyboard::{self, Key, Modifiers};
use iced::{Element, Size, Subscription, Task, Theme, window};

use crate::settings_file;
use crate::theme::{Palettes, Tokens};
use crate::ui::{self, Ui};

/// Welche Art Fenster eine Fenster-ID ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Main,
    Settings,
}

/// Nachrichten der Oberfläche.
#[derive(Debug, Clone)]
pub enum Message {
    /// Das System meldet hell oder dunkel (beim Start und bei jeder Umschaltung).
    SystemTheme(iced::theme::Mode),
    WindowOpened(window::Id, WindowKind),
    WindowClosed(window::Id),
    OpenSettings,
    ColorSchemeSelected(ColorScheme),
    /// Erstes gezeichnetes Bild (für die Startzeit-Messung).
    Frame,
    Noop,
}

/// Alles, was zum Start gebraucht wird.
#[derive(Debug, Clone)]
pub struct BootConfig {
    pub tokens: Tokens,
    pub settings: Settings,
    /// Wohin Einstellungen gespeichert werden; `None` = nie speichern (Tests, neuere Datei).
    pub settings_path: Option<PathBuf>,
    /// Zeitpunkt des Programmstarts.
    pub started: Instant,
    /// Nach dem ersten Bild Startzeit ausgeben und beenden (`FRANKO_STARTUP_PROBE=1`).
    pub startup_probe: bool,
}

/// Der Anwendungszustand.
pub struct Franko {
    tokens: Tokens,
    palettes: Palettes,
    themes: (Theme, Theme),
    pub settings: Settings,
    settings_path: Option<PathBuf>,
    pub system_mode: Option<Mode>,
    windows: BTreeMap<window::Id, WindowKind>,
    started: Instant,
    first_frame_seen: bool,
    startup_probe: bool,
}

impl Franko {
    /// Zustand ohne Fenster (für Tests und als Grundlage von [`Franko::boot`]).
    pub fn new(config: BootConfig) -> Result<Self, crate::theme::TokenError> {
        let palettes = Palettes::from_tokens(&config.tokens)?;
        let themes = (palettes.light.iced_theme(), palettes.dark.iced_theme());
        Ok(Self {
            tokens: config.tokens,
            palettes,
            themes,
            settings: config.settings,
            settings_path: config.settings_path,
            system_mode: None,
            windows: BTreeMap::new(),
            started: config.started,
            first_frame_seen: false,
            startup_probe: config.startup_probe,
        })
    }

    /// Start: Hauptfenster öffnen und das Farbschema des Systems abfragen.
    pub fn boot(self) -> (Self, Task<Message>) {
        let (_, open) = window::open(main_window_settings());
        let tasks = Task::batch([
            iced::system::theme().map(Message::SystemTheme),
            open.map(|id| Message::WindowOpened(id, WindowKind::Main)),
        ]);
        (self, tasks)
    }

    /// Das aktuell gültige Schema.
    pub fn mode(&self) -> Mode {
        self.settings
            .appearance
            .color_scheme
            .resolve(self.system_mode)
    }

    pub fn ui(&self) -> Ui<'_> {
        Ui {
            p: self.palettes.get(self.mode()),
            t: &self.tokens,
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::SystemTheme(mode) => {
                self.system_mode = match mode {
                    iced::theme::Mode::Dark => Some(Mode::Dark),
                    iced::theme::Mode::Light => Some(Mode::Light),
                    iced::theme::Mode::None => None,
                };
                tracing::debug!(?self.system_mode, "Farbschema des Systems");
                Task::none()
            }
            Message::WindowOpened(id, kind) => {
                self.windows.insert(id, kind);
                Task::none()
            }
            Message::WindowClosed(id) => match self.windows.remove(&id) {
                // Das Hauptfenster schließen beendet Franko.
                Some(WindowKind::Main) => iced::exit(),
                _ => Task::none(),
            },
            Message::OpenSettings => {
                if let Some((id, _)) = self
                    .windows
                    .iter()
                    .find(|(_, kind)| **kind == WindowKind::Settings)
                {
                    return window::gain_focus(*id);
                }
                let (_, open) = window::open(settings_window_settings());
                open.map(|id| Message::WindowOpened(id, WindowKind::Settings))
            }
            Message::ColorSchemeSelected(scheme) => {
                self.settings.appearance.color_scheme = scheme;
                self.save_settings();
                Task::none()
            }
            Message::Frame => {
                if self.first_frame_seen {
                    return Task::none();
                }
                self.first_frame_seen = true;
                let elapsed = self.started.elapsed();
                tracing::info!(ms = elapsed.as_millis() as u64, "Hauptfenster sichtbar");
                if self.startup_probe {
                    let epoch_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis())
                        .unwrap_or_default();
                    println!(
                        "FRANKO_STARTUP first_frame_epoch_ms={epoch_ms} since_main_ms={}",
                        elapsed.as_millis()
                    );
                    return iced::exit();
                }
                Task::none()
            }
            Message::Noop => Task::none(),
        }
    }

    fn save_settings(&self) {
        if let Some(path) = &self.settings_path
            && let Err(e) = settings_file::save(path, &self.settings)
        {
            tracing::error!(error = %e, "Einstellungen nicht gespeichert");
        }
    }

    pub fn view(&self, window: window::Id) -> Element<'_, Message> {
        match self.windows.get(&window) {
            Some(WindowKind::Settings) => {
                ui::settings_window::view(self.ui(), self.settings.appearance.color_scheme)
            }
            // Fenster, deren Öffnen noch nicht gemeldet ist, sind das Hauptfenster.
            Some(WindowKind::Main) | None => self.main_view(),
        }
    }

    /// Inhalt des Hauptfensters.
    pub fn main_view(&self) -> Element<'_, Message> {
        ui::main_window::view(self.ui())
    }

    pub fn title(&self, window: window::Id) -> String {
        match self.windows.get(&window) {
            Some(WindowKind::Settings) => "Einstellungen – Franko".to_owned(),
            _ => "Franko".to_owned(),
        }
    }

    pub fn theme(&self, _window: window::Id) -> Theme {
        match self.mode() {
            Mode::Light => self.themes.0.clone(),
            Mode::Dark => self.themes.1.clone(),
        }
    }

    pub fn style(&self, _theme: &Theme) -> iced::theme::Style {
        let p = self.palettes.get(self.mode());
        iced::theme::Style {
            background_color: p.background,
            text_color: p.text,
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            iced::system::theme_changes().map(Message::SystemTheme),
            window::close_events().map(Message::WindowClosed),
            keyboard::listen().filter_map(shortcut),
        ];
        if !self.first_frame_seen {
            subs.push(window::frames().map(|_| Message::Frame));
        }
        Subscription::batch(subs)
    }
}

/// Tastenkürzel, die überall gelten.
fn shortcut(event: keyboard::Event) -> Option<Message> {
    match event {
        keyboard::Event::KeyPressed { key, modifiers, .. }
            if modifiers.command() && !modifiers.contains(Modifiers::SHIFT) =>
        {
            match key.as_ref() {
                // Strg+, (macOS: Cmd+,) öffnet die Einstellungen.
                Key::Character(",") => Some(Message::OpenSettings),
                _ => None,
            }
        }
        _ => None,
    }
}

fn main_window_settings() -> window::Settings {
    window::Settings {
        size: Size::new(1440.0, 900.0),
        min_size: Some(Size::new(960.0, 560.0)),
        ..window::Settings::default()
    }
}

fn settings_window_settings() -> window::Settings {
    window::Settings {
        size: Size::new(760.0, 520.0),
        min_size: Some(Size::new(560.0, 400.0)),
        ..window::Settings::default()
    }
}
