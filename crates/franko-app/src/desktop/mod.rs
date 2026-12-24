//! Desktop-Integration (M14): Symbol im Infobereich mit Zahl ungelesener Mails und
//! Benachrichtigungen über neue Mails.
//!
//! - Linux: eigener StatusNotifierItem und `org.freedesktop.Notifications`, beides über D-Bus
//!   (zbus, ADR 0018) – ohne GTK.
//! - Windows und macOS: `tray-icon` und `notify-rust`.
//!
//! Was der Nutzer dort anklickt, kommt als [`DesktopEvent`] über [`events`] in die App.

pub mod icon;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;

#[cfg(any(windows, target_os = "macos"))]
mod native;
#[cfg(any(windows, target_os = "macos"))]
use native as platform;

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
mod platform {
    //! Andere Systeme: weder Infobereich noch Benachrichtigungen.
    use super::{Labels, icon::Rgba};

    pub struct Tray;

    impl Tray {
        pub fn start(_labels: Labels, _icon: Rgba, _tooltip: String) -> Option<Self> {
            None
        }

        pub fn update(&self, _icon: Rgba, _tooltip: String, _unread: u32) {}
    }

    pub fn notify(
        _key: u64,
        _title: String,
        _body: String,
        _open: Option<i64>,
        _open_label: String,
    ) {
    }

    pub fn close_notification(_key: u64) {}

    pub fn show_badge(_unread: u32) {}

    pub fn clear_badge() {}
}

use std::sync::{Mutex, OnceLock};

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// Was im Infobereich oder in einer Benachrichtigung angeklickt wurde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopEvent {
    /// Hauptfenster zeigen (und nach vorn holen).
    Show,
    /// Hauptfenster zeigen oder, wenn es vorn ist, verstecken (Klick auf das Symbol).
    Toggle,
    /// Franko beenden.
    Quit,
    /// Mail öffnen (Zeilen-ID im Cache).
    Open(i64),
    /// Der Infobereich ist da bzw. fehlt (Linux: kein StatusNotifierWatcher).
    TrayAvailable(bool),
}

type Channel = (
    UnboundedSender<DesktopEvent>,
    Mutex<Option<UnboundedReceiver<DesktopEvent>>>,
);

fn channel() -> &'static Channel {
    static CHANNEL: OnceLock<Channel> = OnceLock::new();
    CHANNEL.get_or_init(|| {
        let (tx, rx) = unbounded_channel();
        (tx, Mutex::new(Some(rx)))
    })
}

/// Meldet ein Ereignis an die App (aus beliebigen Threads).
pub(crate) fn send(event: DesktopEvent) {
    let _ = channel().0.send(event);
}

/// Strom der Ereignisse für `Subscription::run`. Es gibt nur einen Empfänger; ein zweiter
/// Strom bleibt still.
pub fn events() -> impl iced::futures::Stream<Item = DesktopEvent> {
    iced::stream::channel(
        16,
        async |mut out: iced::futures::channel::mpsc::Sender<DesktopEvent>| {
            use iced::futures::SinkExt as _;
            let rx = channel().1.lock().ok().and_then(|mut r| r.take());
            let Some(mut rx) = rx else {
                std::future::pending::<()>().await;
                return;
            };
            while let Some(event) = rx.recv().await {
                if out.send(event).await.is_err() {
                    break;
                }
            }
        },
    )
}

/// Beschriftungen des Menüs im Infobereich (übersetzt).
#[derive(Debug, Clone)]
pub struct Labels {
    pub title: String,
    pub open: String,
    pub quit: String,
}

/// Symbol im Infobereich. `None`, wenn das System keinen hat.
pub struct Tray {
    inner: platform::Tray,
    shown: Option<(u32, String)>,
}

impl Tray {
    /// Legt das Symbol an. Unter macOS und Windows auf dem Haupt-Thread aufrufen, wenn die
    /// Ereignisschleife läuft (also aus `update`).
    pub fn start(labels: Labels, icon: icon::Rgba, tooltip: String) -> Option<Self> {
        platform::Tray::start(labels, icon, tooltip).map(|inner| Self { inner, shown: None })
    }

    /// Zahl ungelesener Mails zeigen; zeichnet nur neu, wenn sich etwas ändert.
    pub fn show_unread(&mut self, unread: u32, tooltip: String, colors: icon::IconColors) {
        if self.shown.as_ref() == Some(&(unread, tooltip.clone())) {
            return;
        }
        let Some(img) = icon::render(ICON_SIZE, colors, unread) else {
            return;
        };
        self.inner.update(img, tooltip.clone(), unread);
        self.shown = Some((unread, tooltip));
    }
}

/// Kantenlänge des gezeichneten Symbols; das System skaliert.
pub const ICON_SIZE: u32 = 64;

/// Kennung der App beim Desktop: Wayland-App-ID, `StartupWMClass` und Name der
/// `.desktop`-Datei (`packaging/linux/franko.desktop`), Hinweis `desktop-entry` in
/// Benachrichtigungen.
pub const APP_ID: &str = "franko";

/// Dieselbe Kennung im Flatpak: Dort müssen Starter und Symbole wie die App heißen (ADR 0026).
pub const FLATPAK_ID: &str = "org.franko_mail.Franko";

/// Läuft Franko als Flatpak? Die Datei legt Flatpak in jede Sandbox; anders als die Variable
/// `FLATPAK_ID` erbt sie kein Programm, das von dort gestartet wurde.
pub fn in_flatpak() -> bool {
    cfg!(target_os = "linux") && std::path::Path::new("/.flatpak-info").exists()
}

/// Kennung dieses laufenden Franko: [`APP_ID`] oder [`FLATPAK_ID`].
pub fn app_id() -> &'static str {
    if in_flatpak() { FLATPAK_ID } else { APP_ID }
}

/// Benachrichtigung zeigen. `key`: Kennung für [`close_notification`]; `open`: Klick öffnet
/// diese Mail (wo das System Klicks meldet).
pub fn notify(key: u64, title: String, body: String, open: Option<i64>, open_label: String) {
    platform::notify(key, title, body, open, open_label);
}

/// Benachrichtigung zurücknehmen, wo das System es kann (Linux).
pub fn close_notification(key: u64) {
    platform::close_notification(key);
}

/// Zahl ungelesener Mails am Eintrag in der Taskleiste (Linux: Dash to Panel, Dash to Dock,
/// KDE Plasma).
pub fn show_badge(unread: u32) {
    platform::show_badge(unread);
}

/// Beim Beenden: die Zahl am Eintrag in der Taskleiste wegnehmen.
pub fn clear_badge() {
    platform::clear_badge();
}
