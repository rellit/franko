//! Hauptfenster merken: Größe, Lage und „maximiert“ stehen in `settings.toml` (`[window]`) und
//! gelten beim nächsten Start.
//!
//! Gemerkt werden Größe und Lage nur, solange das Fenster nicht maximiert ist – sonst bekäme es
//! beim Verkleinern die Maße des Bildschirms. Unter Wayland erfährt ein Programm die Lage seiner
//! Fenster nicht und kann sie auch nicht setzen; dort bleibt es bei Größe und „maximiert“.

use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Duration;

use franko_core::settings::MainWindow;
use iced::{Point, Size, Task, window};

use super::{Franko, Message, WindowKind};

/// Größe beim ersten Start.
const DEFAULT: Size = Size::new(1440.0, 900.0);
/// Kleinste Größe des Hauptfensters.
const MIN: Size = Size::new(960.0, 560.0);
/// So lange muss das Fenster stillstehen, bis gespeichert wird.
const SETTLE: Duration = Duration::from_secs(1);
/// Windows meldet minimierte Fenster an der Stelle −32000.
const PARKED: f32 = -30_000.0;

/// Laufender Zustand.
#[derive(Debug, Default)]
pub(super) struct Geometry {
    /// Zuletzt gemeldete Lage, auch maximiert.
    at: Option<Point>,
    /// Zählt Änderungen; nur die letzte speichert.
    serial: u64,
    /// Noch nicht gespeichert.
    dirty: bool,
    /// Beim Öffnen maximieren, siehe [`Franko::maximize_again`].
    pub(super) maximize: bool,
}

/// Fenster-Einstellungen mit dem gemerkten Stand.
pub(super) fn window_settings(saved: Option<MainWindow>) -> window::Settings {
    let saved = saved.filter(|w| w.width > 0 && w.height > 0);
    window::Settings {
        size: saved.map_or(DEFAULT, |w| {
            Size::new(
                (w.width as f32).max(MIN.width),
                (w.height as f32).max(MIN.height),
            )
        }),
        position: saved
            .and_then(|w| w.x.zip(w.y))
            .map_or(window::Position::Default, |(x, y)| {
                position(x, y, cfg!(windows))
            }),
        maximized: saved.is_some_and(|w| w.maximized),
        min_size: Some(MIN),
        // Schließen entscheidet `close_main`: beenden oder in den Infobereich.
        exit_on_close_request: false,
        ..window::Settings::default()
    }
}

/// Gemerkte Lage für [`on_primary`], das als Funktionszeiger nichts mitnehmen kann.
static SAVED_X: AtomicI32 = AtomicI32::new(0);
static SAVED_Y: AtomicI32 = AtomicI32::new(0);

/// Lage beim Öffnen. Windows öffnet ein Fenster auch dort, wo kein Bildschirm mehr ist (abgezogener
/// zweiter Monitor); `primary_only` hält es deshalb auf dem Hauptbildschirm. Unter X11 und macOS
/// holt das System solche Fenster selbst zurück.
fn position(x: i32, y: i32, primary_only: bool) -> window::Position {
    if primary_only {
        SAVED_X.store(x, Ordering::Relaxed);
        SAVED_Y.store(y, Ordering::Relaxed);
        window::Position::SpecificWith(on_primary)
    } else {
        window::Position::Specific(Point::new(x as f32, y as f32))
    }
}

fn on_primary(window: Size, screen: Size) -> Point {
    let saved = Point::new(
        SAVED_X.load(Ordering::Relaxed) as f32,
        SAVED_Y.load(Ordering::Relaxed) as f32,
    );
    clamp(saved, window, screen)
}

/// Rückt ein Fenster ganz auf den Bildschirm; ist es größer, bleibt die linke obere Ecke sichtbar.
fn clamp(at: Point, window: Size, screen: Size) -> Point {
    Point::new(
        at.x.min(screen.width - window.width).max(0.0),
        at.y.min(screen.height - window.height).max(0.0),
    )
}

impl Franko {
    /// Hauptfenster verschoben: Lage merken und den Zustand abfragen (maximiert zählt nicht).
    pub(super) fn main_moved(&mut self, window: window::Id, at: Point) -> Task<Message> {
        if self.window_kind(window) != Some(WindowKind::Main) || at.x < PARKED || at.y < PARKED {
            return Task::none();
        }
        self.geometry.at = Some(at);
        window::is_maximized(window).map(move |on| Message::WindowMaximized(window, on))
    }

    /// Übernimmt Größe, Lage und Zustand des Hauptfensters; gespeichert wird, wenn es stillsteht.
    pub(super) fn remember_geometry(
        &mut self,
        window: window::Id,
        maximized: bool,
    ) -> Task<Message> {
        if self.windows.get(&window) != Some(&WindowKind::Main) {
            return Task::none();
        }
        let old = self.settings.window;
        let mut new = old.unwrap_or(MainWindow {
            width: DEFAULT.width as u32,
            height: DEFAULT.height as u32,
            ..MainWindow::default()
        });
        new.maximized = maximized;
        // Minimiert meldet Windows eine Größe von 0.
        if !maximized && self.main_width >= 1.0 && self.main_height >= 1.0 {
            new.width = self.main_width.round() as u32;
            new.height = self.main_height.round() as u32;
            if let Some(at) = self.geometry.at {
                new.x = Some(at.x.round() as i32);
                new.y = Some(at.y.round() as i32);
            }
        }
        if old == Some(new) {
            return Task::none();
        }
        self.settings.window = Some(new);
        self.geometry.dirty = true;
        self.geometry.serial += 1;
        let serial = self.geometry.serial;
        Task::perform(async { tokio::time::sleep(SETTLE).await }, move |()| {
            Message::GeometrySettled(serial)
        })
    }

    pub(super) fn geometry_settled(&mut self, serial: u64) {
        if serial == self.geometry.serial {
            self.save_geometry();
        }
    }

    /// Speichert, falls sich seit dem letzten Mal etwas geändert hat.
    pub(super) fn save_geometry(&mut self) {
        if std::mem::take(&mut self.geometry.dirty) {
            self.save_settings();
        }
    }

    /// Maximiert das Hauptfenster nach dem Öffnen noch einmal: Iced legt Fenster unsichtbar an,
    /// und unter X11 übergeht der Fenstermanager den Wunsch dann.
    pub(super) fn maximize_again(&mut self, window: window::Id) -> Task<Message> {
        if std::mem::take(&mut self.geometry.maximize) {
            window::maximize(window, true)
        } else {
            Task::none()
        }
    }

    /// Verkleinert das Hauptfenster, wenn es nicht auf den Bildschirm passt (zuletzt an einem
    /// größeren benutzt).
    pub(super) fn fit_to_screen(
        &mut self,
        window: window::Id,
        screen: Option<Size>,
    ) -> Task<Message> {
        let Some(screen) = screen.filter(|s| s.width >= 1.0 && s.height >= 1.0) else {
            return Task::none();
        };
        if self.settings.window.is_none()
            || self.maximized.contains(&window)
            || (self.main_width <= screen.width && self.main_height <= screen.height)
        {
            return Task::none();
        }
        window::resize(
            window,
            Size::new(
                self.main_width.min(screen.width),
                self.main_height.min(screen.height),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_saved_window_the_defaults_apply() {
        for saved in [None, Some(MainWindow::default())] {
            let s = window_settings(saved);
            assert_eq!(s.size, DEFAULT);
            assert!(matches!(s.position, window::Position::Default));
            assert!(!s.maximized);
        }
    }

    #[test]
    fn saved_size_and_state_come_back() {
        let s = window_settings(Some(MainWindow {
            width: 1200,
            height: 300,
            x: None,
            y: Some(5),
            maximized: true,
        }));
        assert_eq!(s.size, Size::new(1200.0, MIN.height));
        // Nur eine Koordinate: keine Lage.
        assert!(matches!(s.position, window::Position::Default));
        assert!(s.maximized);
    }

    #[test]
    fn windows_from_a_missing_screen_come_back() {
        let (window, screen) = (Size::new(1000.0, 600.0), Size::new(1920.0, 1080.0));
        let at = |x, y| clamp(Point::new(x, y), window, screen);
        assert_eq!(at(100.0, 50.0), Point::new(100.0, 50.0));
        assert_eq!(at(2500.0, 50.0), Point::new(920.0, 50.0));
        assert_eq!(at(-1800.0, 900.0), Point::new(0.0, 480.0));
        assert_eq!(
            clamp(Point::new(10.0, 10.0), Size::new(3000.0, 2000.0), screen),
            Point::ORIGIN
        );
        assert!(matches!(
            position(-1800, 40, false),
            window::Position::Specific(p) if p == Point::new(-1800.0, 40.0)
        ));
        let window::Position::SpecificWith(place) = position(2500, 50, true) else {
            panic!("auf dem Hauptbildschirm");
        };
        assert_eq!(place(window, screen), Point::new(920.0, 50.0));
    }
}
