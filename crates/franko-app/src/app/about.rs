//! Fenster „Über Franko“ und das Hilfe-Menü (M14).

use franko_core::i18n::current;
use iced::{Size, Task, window};

use super::{Franko, Message, WindowKind};
use crate::help::{self, Topic};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AboutTab {
    #[default]
    Info,
    Licenses,
}

/// Zustand des About-Fensters.
#[derive(Debug, Clone, Default)]
pub struct AboutState {
    pub tab: AboutTab,
    pub query: String,
    /// Nur Komponenten mit dieser Lizenz (SPDX-Kennung).
    pub filter: Option<String>,
    /// Gewählte Komponente (Index in `Licenses::components`).
    pub selected: Option<usize>,
    /// Grafik-Backend und -Adapter (von Iced, kommt verzögert).
    pub graphics: Option<String>,
    /// Betriebssystem mit Version.
    pub system: Option<String>,
    /// „Diagnose kopieren“ gerade gedrückt.
    pub copied: bool,
}

#[derive(Debug, Clone)]
pub enum AboutMsg {
    Open,
    Tab(AboutTab),
    Query(String),
    Filter(Option<String>),
    Select(usize),
    Copy,
    /// Systeminformationen: Grafik, System.
    Info(String, Option<String>),
}

fn about_window_settings() -> window::Settings {
    window::Settings {
        size: Size::new(1000.0, 760.0),
        min_size: Some(Size::new(720.0, 520.0)),
        ..window::Settings::default()
    }
}

impl Franko {
    pub(super) fn about_update(&mut self, msg: AboutMsg) -> Task<Message> {
        match msg {
            AboutMsg::Open => {
                if let Some(id) = self.window_of(WindowKind::About) {
                    return window::gain_focus(id);
                }
                self.about.copied = false;
                let (_, open) = window::open(self.decorate(about_window_settings()));
                Task::batch([
                    open.map(|id| Message::WindowOpened(id, WindowKind::About)),
                    iced::system::information().map(|i| {
                        let graphics = if i.graphics_adapter.trim().is_empty() {
                            i.graphics_backend
                        } else {
                            format!("{} ({})", i.graphics_backend, i.graphics_adapter)
                        };
                        Message::About(AboutMsg::Info(graphics, i.system_version))
                    }),
                ])
            }
            AboutMsg::Tab(tab) => {
                self.about.tab = tab;
                Task::none()
            }
            AboutMsg::Query(q) => {
                self.about.query = q;
                Task::none()
            }
            AboutMsg::Filter(f) => {
                self.about.filter = f;
                Task::none()
            }
            AboutMsg::Select(i) => {
                self.about.selected = Some(i);
                Task::none()
            }
            AboutMsg::Copy => {
                self.about.copied = true;
                iced::clipboard::write(crate::about::diagnostics(
                    self.about.graphics.as_deref(),
                    self.about.system.as_deref(),
                ))
            }
            AboutMsg::Info(graphics, system) => {
                self.about.graphics = Some(graphics);
                self.about.system = system;
                Task::none()
            }
        }
    }

    /// Hilfe zum Fenster, in dem F1 gedrückt wurde.
    pub(super) fn help_topic(&self, window: window::Id) -> Topic {
        if self.composers.contains_key(&window) {
            return Topic::Compose;
        }
        match self.windows.get(&window) {
            Some(WindowKind::Settings) => Topic::Settings(self.settings_page),
            Some(WindowKind::AccountWizard) => Topic::Account,
            Some(WindowKind::Passwords) => Topic::SignIn,
            Some(WindowKind::Mail) => Topic::Reading,
            Some(WindowKind::About) => Topic::About,
            Some(WindowKind::Compose) => Topic::Compose,
            Some(WindowKind::Main) | None => Topic::Interface,
        }
    }

    /// Öffnet die Hilfe zu einem Thema im Browser.
    pub(super) fn open_help(&mut self, topic: Topic) -> Task<Message> {
        self.update(Message::OpenLink(help::url(topic, current())))
    }
}
