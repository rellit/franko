//! Windows und macOS: Infobereich bzw. Menüleiste über `tray-icon`, Benachrichtigungen über
//! `notify-rust`. Das Symbol entsteht auf dem Haupt-Thread (Ereignisschleife von winit).

use std::sync::atomic::{AtomicUsize, Ordering};

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::icon::Rgba;
use super::{DesktopEvent, Labels, send};

pub struct Tray {
    icon: TrayIcon,
}

fn image(icon: Rgba) -> Option<tray_icon::Icon> {
    tray_icon::Icon::from_rgba(icon.data, icon.width, icon.height)
        .inspect_err(|e| tracing::warn!(error = %e, "Symbol für den Infobereich ungültig"))
        .ok()
}

impl Tray {
    pub fn start(labels: Labels, icon: Rgba, tooltip: String) -> Option<Self> {
        let menu = Menu::new();
        let open = MenuItem::new(&labels.open, true, None);
        let quit = MenuItem::new(&labels.quit, true, None);
        let built = menu
            .append(&open)
            .and_then(|()| menu.append(&PredefinedMenuItem::separator()))
            .and_then(|()| menu.append(&quit));
        if let Err(e) = built {
            tracing::warn!(error = %e, "Menü für den Infobereich nicht angelegt");
            return None;
        }
        let (open_id, quit_id) = (open.id().clone(), quit.id().clone());
        // muda erwartet den Handler als `Arc` (MenuEventHandler), tray-icon nimmt die Closure.
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
            if event.id == open_id {
                send(DesktopEvent::Show);
            } else if event.id == quit_id {
                send(DesktopEvent::Quit);
            }
        })));
        TrayIconEvent::set_event_handler(Some(|event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                send(DesktopEvent::Toggle);
            }
        }));
        let mut builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip(&tooltip);
        // Unter Windows öffnet der linke Klick das Fenster, der rechte das Menü; unter macOS
        // öffnet jeder Klick das Menü (wie bei anderen Symbolen der Menüleiste).
        if cfg!(windows) {
            builder = builder.with_menu_on_left_click(false);
        }
        if let Some(img) = image(icon) {
            builder = builder.with_icon(img);
        }
        match builder.build() {
            Ok(icon) => {
                send(DesktopEvent::TrayAvailable(true));
                Some(Self { icon })
            }
            Err(e) => {
                tracing::warn!(error = %e, "Symbol im Infobereich nicht angelegt");
                send(DesktopEvent::TrayAvailable(false));
                None
            }
        }
    }

    pub fn update(&self, icon: Rgba, tooltip: String, unread: u32) {
        if let Some(img) = image(icon)
            && let Err(e) = self.icon.set_icon(Some(img))
        {
            tracing::warn!(error = %e, "Symbol im Infobereich nicht aktualisiert");
        }
        let _ = self.icon.set_tooltip(Some(&tooltip));
        // macOS zeigt die Zahl zusätzlich neben dem Symbol in der Menüleiste.
        if cfg!(target_os = "macos") {
            self.icon.set_title(
                (unread > 0).then(|| super::icon::badge_text(unread).unwrap_or_default()),
            );
        }
    }
}

/// Gleichzeitig wartende Benachrichtigungen (je ein Thread, der auf den Klick wartet).
static WAITING: AtomicUsize = AtomicUsize::new(0);
const MAX_WAITING: usize = 16;

/// Windows und macOS lassen gezeigte Meldungen im Mitteilungszentrum; sie zählen dort nicht am
/// Eintrag in der Taskleiste.
pub fn close_notification(_key: u64) {}

/// Die Zahl steht im Symbol des Infobereichs bzw. der Menüleiste.
pub fn show_badge(_unread: u32) {}

pub fn clear_badge() {}

pub fn notify(_key: u64, title: String, body: String, open: Option<i64>, _open_label: String) {
    let mut n = notify_rust::Notification::new();
    n.summary(&title).body(&body).appname("Franko");
    #[cfg(windows)]
    if let Some(id) = app_user_model_id() {
        n.app_id(id);
    }
    // Unter macOS wartet jede Meldung (siehe `show`), unter Windows nur die mit Ziel.
    let wants_wait = open.is_some() || cfg!(target_os = "macos");
    let wait = wants_wait && WAITING.fetch_add(1, Ordering::SeqCst) < MAX_WAITING;
    if wants_wait && !wait {
        WAITING.fetch_sub(1, Ordering::SeqCst);
    }
    let spawned = std::thread::Builder::new()
        .name("franko-notify".to_owned())
        .spawn(move || {
            let on_response = move |r: &notify_rust::NotificationResponse| {
                if let (notify_rust::NotificationResponse::Default, Some(mail)) = (r, open) {
                    send(DesktopEvent::Open(mail));
                }
            };
            let result = show(n, wait, on_response);
            if wait {
                WAITING.fetch_sub(1, Ordering::SeqCst);
            }
            if let Err(e) = result {
                tracing::warn!(error = %e, "Benachrichtigung nicht gezeigt");
            }
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "Benachrichtigung nicht gezeigt");
    }
}

#[cfg(windows)]
fn show(
    n: notify_rust::Notification,
    wait: bool,
    on_response: impl FnOnce(&notify_rust::NotificationResponse),
) -> notify_rust::error::Result<()> {
    let handle = n.show()?;
    if wait {
        handle.wait_for_response(on_response)?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn show(
    n: notify_rust::Notification,
    wait: bool,
    on_response: impl FnOnce(&notify_rust::NotificationResponse),
) -> notify_rust::error::Result<()> {
    // `show` sendet unter macOS nichts; erst das Warten schickt die Meldung ab und blockiert bis
    // Klick oder Schließen. Ohne freien Warteplatz entfällt die Meldung.
    if !wait {
        return Ok(());
    }
    notify_rust::NotificationHandle::new(n).wait_for_response(on_response)
}

/// AppUserModelID am Startmenü-Eintrag des MSI (`packaging/windows/franko.wxs`).
#[cfg(windows)]
const APP_USER_MODEL_ID: &str = "rellit.Franko";

/// Die eigene Kennung nur, wenn das MSI den Startmenü-Eintrag angelegt hat: Eine Kennung ohne
/// Verknüpfung zeigt Windows gar nicht an (ZIP-Paket); dann bleibt die Vorgabe von notify-rust.
#[cfg(windows)]
fn app_user_model_id() -> Option<&'static str> {
    use std::path::PathBuf;
    static FOUND: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let found = *FOUND.get_or_init(|| {
        let link = |base: &str| {
            std::env::var_os(base).map(|b| {
                PathBuf::from(b)
                    .join(r"Microsoft\Windows\Start Menu\Programs\Franko.lnk")
                    .is_file()
            })
        };
        link("ProgramData").unwrap_or(false) || link("APPDATA").unwrap_or(false)
    });
    found.then_some(APP_USER_MODEL_ID)
}
