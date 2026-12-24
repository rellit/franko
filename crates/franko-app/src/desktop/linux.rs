//! Linux: Infobereich als StatusNotifierItem (KDE, GNOME mit AppIndicator-Erweiterung, Xfce …)
//! samt Menü über `com.canonical.dbusmenu`, Benachrichtigungen über
//! `org.freedesktop.Notifications`. Alles über D-Bus mit zbus, ohne GTK (ADR 0018).

use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use zbus::blocking::Connection;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use super::icon::Rgba;
use super::{DesktopEvent, Labels, send};

/// Menüeintrag in `GetLayout`: ID, Eigenschaften, Kinder.
type Layout = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU_PATH: &str = "/MenuBar";
const ITEM_IFACE: &str = "org.kde.StatusNotifierItem";

type Pixmaps = Vec<(i32, i32, Vec<u8>)>;

fn pixmaps(icon: &Rgba) -> Pixmaps {
    vec![(icon.width as i32, icon.height as i32, icon.argb())]
}

struct Item {
    title: String,
    tooltip: String,
    icon: Pixmaps,
}

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property)]
    fn category(&self) -> String {
        "Communications".to_owned()
    }

    #[zbus(property)]
    fn id(&self) -> String {
        super::app_id().to_owned()
    }

    #[zbus(property)]
    fn title(&self) -> String {
        self.title.clone()
    }

    #[zbus(property)]
    fn status(&self) -> String {
        "Active".to_owned()
    }

    #[zbus(property)]
    fn window_id(&self) -> i32 {
        0
    }

    #[zbus(property)]
    fn icon_name(&self) -> String {
        String::new()
    }

    #[zbus(property)]
    fn icon_pixmap(&self) -> Pixmaps {
        self.icon.clone()
    }

    #[zbus(property)]
    fn overlay_icon_name(&self) -> String {
        String::new()
    }

    #[zbus(property)]
    fn attention_icon_name(&self) -> String {
        String::new()
    }

    #[zbus(property)]
    fn tool_tip(&self) -> (String, Pixmaps, String, String) {
        (
            String::new(),
            Vec::new(),
            self.title.clone(),
            self.tooltip.clone(),
        )
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn menu(&self) -> OwnedObjectPath {
        ObjectPath::from_static_str_unchecked(MENU_PATH).into()
    }

    fn activate(&self, _x: i32, _y: i32) {
        send(DesktopEvent::Toggle);
    }

    fn secondary_activate(&self, _x: i32, _y: i32) {
        send(DesktopEvent::Show);
    }

    fn context_menu(&self, _x: i32, _y: i32) {}

    fn scroll(&self, _delta: i32, _orientation: String) {}

    #[zbus(signal)]
    async fn new_icon(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn new_tool_tip(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Menüeinträge: 1 öffnen, 2 Trennlinie, 3 beenden.
const OPEN: i32 = 1;
const SEPARATOR: i32 = 2;
const QUIT: i32 = 3;

struct Menu {
    labels: Labels,
}

fn owned(value: Value<'_>) -> zbus::fdo::Result<OwnedValue> {
    OwnedValue::try_from(value).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
}

impl Menu {
    fn properties(&self, id: i32) -> HashMap<String, Value<'static>> {
        let mut p = HashMap::new();
        match id {
            0 => {
                p.insert("children-display".to_owned(), Value::from("submenu"));
            }
            OPEN => {
                p.insert("label".to_owned(), Value::from(self.labels.open.clone()));
            }
            SEPARATOR => {
                p.insert("type".to_owned(), Value::from("separator"));
            }
            QUIT => {
                p.insert("label".to_owned(), Value::from(self.labels.quit.clone()));
            }
            _ => {}
        }
        p
    }

    fn owned_properties(&self, id: i32) -> zbus::fdo::Result<HashMap<String, OwnedValue>> {
        self.properties(id)
            .into_iter()
            .map(|(k, v)| owned(v).map(|v| (k, v)))
            .collect()
    }
}

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn text_direction(&self) -> String {
        "ltr".to_owned()
    }

    #[zbus(property)]
    fn status(&self) -> String {
        "normal".to_owned()
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }

    fn get_layout(
        &self,
        parent_id: i32,
        _recursion_depth: i32,
        _property_names: Vec<String>,
    ) -> zbus::fdo::Result<(u32, Layout)> {
        let children = if parent_id == 0 {
            [OPEN, SEPARATOR, QUIT]
                .into_iter()
                .map(|id| owned(Value::from((id, self.properties(id), Vec::<Value>::new()))))
                .collect::<zbus::fdo::Result<Vec<_>>>()?
        } else {
            Vec::new()
        };
        Ok((1, (parent_id, self.owned_properties(parent_id)?, children)))
    }

    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        _property_names: Vec<String>,
    ) -> zbus::fdo::Result<Vec<(i32, HashMap<String, OwnedValue>)>> {
        ids.into_iter()
            .map(|id| self.owned_properties(id).map(|p| (id, p)))
            .collect()
    }

    fn get_property(&self, id: i32, name: String) -> zbus::fdo::Result<OwnedValue> {
        match self.properties(id).remove(&name) {
            Some(v) => owned(v),
            None => Err(zbus::fdo::Error::InvalidArgs(name)),
        }
    }

    fn event(&self, id: i32, event_id: String, _data: OwnedValue, _timestamp: u32) {
        if event_id == "clicked" {
            match id {
                OPEN => send(DesktopEvent::Show),
                QUIT => send(DesktopEvent::Quit),
                _ => {}
            }
        }
    }

    fn event_group(&self, events: Vec<(i32, String, OwnedValue, u32)>) -> Vec<i32> {
        for (id, event_id, data, timestamp) in events {
            self.event(id, event_id, data, timestamp);
        }
        Vec::new()
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (Vec::new(), Vec::new())
    }
}

enum Update {
    Icon(Rgba, String),
}

/// Symbol im Infobereich: ein Thread hält die D-Bus-Verbindung und nimmt Änderungen entgegen.
pub struct Tray {
    tx: mpsc::Sender<Update>,
}

impl Tray {
    pub fn start(labels: Labels, icon: Rgba, tooltip: String) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("franko-tray".to_owned())
            .spawn(move || match serve(labels, icon, tooltip) {
                Ok(conn) => {
                    send(DesktopEvent::TrayAvailable(true));
                    for update in rx {
                        if let Err(e) = apply(&conn, update) {
                            tracing::warn!(error = %e, "Infobereich nicht aktualisiert");
                        }
                    }
                }
                Err(e) => {
                    tracing::info!(error = %e, "Kein Infobereich (StatusNotifierWatcher)");
                    send(DesktopEvent::TrayAvailable(false));
                }
            });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "Infobereich-Thread nicht gestartet");
            return None;
        }
        Some(Self { tx })
    }

    pub fn update(&self, icon: Rgba, tooltip: String, _unread: u32) {
        let _ = self.tx.send(Update::Icon(icon, tooltip));
    }
}

fn serve(labels: Labels, icon: Rgba, tooltip: String) -> zbus::Result<Connection> {
    let item = Item {
        title: labels.title.clone(),
        tooltip,
        icon: pixmaps(&icon),
    };
    let mut builder = zbus::blocking::connection::Builder::session()?
        .serve_at(ITEM_PATH, item)?
        .serve_at(MENU_PATH, Menu { labels })?;
    // Im Flatpak ist die Prozessnummer fast immer dieselbe, der Name träfe also auf den anderer
    // Apps, und die Sandbox gibt ihn nicht frei. Dort meldet sich Franko mit dem eindeutigen
    // Namen der Verbindung an.
    let name = (!super::in_flatpak())
        .then(|| format!("org.kde.StatusNotifierItem-{}-1", std::process::id()));
    if let Some(name) = &name {
        builder = builder.name(name.as_str())?;
    }
    let conn = builder.build()?;
    let name = name
        .or_else(|| conn.unique_name().map(ToString::to_string))
        .ok_or_else(|| zbus::Error::Failure("Verbindung ohne Namen".into()))?;
    conn.call_method(
        Some("org.kde.StatusNotifierWatcher"),
        "/StatusNotifierWatcher",
        Some("org.kde.StatusNotifierWatcher"),
        "RegisterStatusNotifierItem",
        &(name.as_str(),),
    )?;
    Ok(conn)
}

fn apply(conn: &Connection, update: Update) -> zbus::Result<()> {
    let Update::Icon(icon, tooltip) = update;
    let item = conn.object_server().interface::<_, Item>(ITEM_PATH)?;
    {
        let mut item = item.get_mut();
        item.icon = pixmaps(&icon);
        item.tooltip = tooltip;
    }
    for signal in ["NewIcon", "NewToolTip"] {
        conn.emit_signal(None::<&str>, ITEM_PATH, ITEM_IFACE, signal, &())?;
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------------
// Benachrichtigungen

enum Request {
    Show(Note),
    Close(u64),
}

struct Note {
    key: u64,
    title: String,
    body: String,
    open: Option<i64>,
    open_label: String,
}

/// Benachrichtigungs-Dienst: ein Thread sendet, einer hört auf Klicks.
fn notifier() -> Option<&'static Mutex<mpsc::Sender<Request>>> {
    static NOTIFIER: std::sync::OnceLock<Option<Mutex<mpsc::Sender<Request>>>> =
        std::sync::OnceLock::new();
    NOTIFIER
        .get_or_init(|| match start_notifier() {
            Ok(tx) => Some(Mutex::new(tx)),
            Err(e) => {
                tracing::warn!(error = %e, "Benachrichtigungen nicht verfügbar");
                None
            }
        })
        .as_ref()
}

const NOTIFY_DEST: &str = "org.freedesktop.Notifications";
const NOTIFY_PATH: &str = "/org/freedesktop/Notifications";

fn start_notifier() -> zbus::Result<mpsc::Sender<Request>> {
    let conn = Connection::session()?;
    let pending: Arc<Mutex<HashMap<u32, i64>>> = Arc::default();

    // Klicks: `ActionInvoked(id, key)`, „default“ ist der Klick auf die Meldung selbst.
    let proxy = zbus::blocking::Proxy::new(&conn, NOTIFY_DEST, NOTIFY_PATH, NOTIFY_DEST)?;
    let actions = proxy.receive_signal("ActionInvoked")?;
    let clicked = pending.clone();
    std::thread::Builder::new()
        .name("franko-notify-actions".to_owned())
        .spawn(move || {
            for message in actions {
                let Ok((id, key)) = message.body().deserialize::<(u32, String)>() else {
                    continue;
                };
                let mail = clicked.lock().ok().and_then(|mut p| p.remove(&id));
                if let Some(mail) = mail
                    && (key == "default" || key == "open")
                {
                    send(DesktopEvent::Open(mail));
                }
            }
        })
        .map_err(|e| zbus::Error::Failure(e.to_string()))?;

    let (tx, rx) = mpsc::channel::<Request>();
    std::thread::Builder::new()
        .name("franko-notify".to_owned())
        .spawn(move || {
            // Kennung der App → Nummer beim Benachrichtigungs-Dienst.
            let mut shown: HashMap<u64, u32> = HashMap::new();
            for r in rx {
                let r = match r {
                    Request::Show(note) => note,
                    Request::Close(key) => {
                        if let Some(id) = shown.remove(&key)
                            && let Err(e) = conn.call_method(
                                Some(NOTIFY_DEST),
                                NOTIFY_PATH,
                                Some(NOTIFY_DEST),
                                "CloseNotification",
                                &(id,),
                            )
                        {
                            // Der Nutzer hat sie meist schon selbst geschlossen.
                            tracing::debug!(error = %e, "Benachrichtigung nicht zurückgenommen");
                        }
                        continue;
                    }
                };
                let actions: Vec<&str> = match r.open {
                    Some(_) => vec!["default", r.open_label.as_str()],
                    None => Vec::new(),
                };
                let mut hints: HashMap<&str, Value<'_>> = HashMap::new();
                hints.insert("category", Value::from("email.arrived"));
                // Damit der Desktop Symbol und Einstellungen aus der `.desktop`-Datei nimmt.
                hints.insert("desktop-entry", Value::from(super::app_id()));
                let reply = conn.call_method(
                    Some(NOTIFY_DEST),
                    NOTIFY_PATH,
                    Some(NOTIFY_DEST),
                    "Notify",
                    &(
                        "Franko",
                        0u32,
                        "mail-unread",
                        r.title.as_str(),
                        escape(&r.body),
                        actions,
                        hints,
                        -1i32,
                    ),
                );
                match reply.and_then(|m| m.body().deserialize::<u32>()) {
                    Ok(id) => {
                        shown.insert(r.key, id);
                        if let (Some(mail), Ok(mut p)) = (r.open, pending.lock()) {
                            // Alte Einträge nicht ewig halten.
                            if p.len() > 200 {
                                p.clear();
                            }
                            p.insert(id, mail);
                        }
                    }
                    Err(e) => tracing::warn!(error = %e, "Benachrichtigung nicht gezeigt"),
                }
            }
        })
        .map_err(|e| zbus::Error::Failure(e.to_string()))?;
    Ok(tx)
}

/// Der Text einer Benachrichtigung darf einfaches Markup enthalten: Zeichen maskieren.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn notify(key: u64, title: String, body: String, open: Option<i64>, open_label: String) {
    if let Some(tx) = notifier()
        && let Ok(tx) = tx.lock()
    {
        let _ = tx.send(Request::Show(Note {
            key,
            title,
            body,
            open,
            open_label,
        }));
    }
}

pub fn close_notification(key: u64) {
    if let Some(tx) = notifier()
        && let Ok(tx) = tx.lock()
    {
        let _ = tx.send(Request::Close(key));
    }
}

// ------------------------------------------------------------------------------------------------
// Zahl am Eintrag in der Taskleiste (`com.canonical.Unity.LauncherEntry`)

/// Verbindung und zuletzt gemeldete Zahl. Meldungen gehen als Signal hinaus, niemand antwortet.
type Badge = Option<(Connection, u32)>;

fn badge() -> &'static Mutex<Badge> {
    static BADGE: std::sync::OnceLock<Mutex<Badge>> = std::sync::OnceLock::new();
    BADGE.get_or_init(|| {
        let conn = Connection::session()
            .inspect_err(|e| tracing::info!(error = %e, "Keine Zahl in der Taskleiste"))
            .ok();
        // Eine Zahl, die nie vorkommt: Die erste Meldung geht immer hinaus.
        Mutex::new(conn.map(|c| (c, u32::MAX)))
    })
}

pub fn show_badge(unread: u32) {
    let Ok(mut badge) = badge().lock() else {
        return;
    };
    let Some((conn, last)) = badge.as_mut().filter(|(_, last)| *last != unread) else {
        return;
    };
    match conn.emit_signal(
        None::<&str>,
        "/com/canonical/Unity/LauncherEntry",
        "com.canonical.Unity.LauncherEntry",
        "Update",
        &launcher_entry(super::app_id(), unread),
    ) {
        Ok(()) => *last = unread,
        Err(e) => tracing::debug!(error = %e, "Zahl in der Taskleiste nicht gemeldet"),
    }
}

pub fn clear_badge() {
    show_badge(0);
}

fn launcher_entry(app_id: &str, unread: u32) -> (String, HashMap<&'static str, Value<'static>>) {
    (
        format!("application://{app_id}.desktop"),
        HashMap::from([
            ("count", Value::from(i64::from(unread))),
            ("count-visible", Value::from(unread > 0)),
        ]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_is_escaped() {
        assert_eq!(escape("a < b & c > d"), "a &lt; b &amp; c &gt; d");
    }

    #[test]
    fn taskbar_count_is_hidden_without_unread_mail() {
        let (app, props) = launcher_entry(crate::desktop::APP_ID, 3);
        assert_eq!(app, "application://franko.desktop");
        assert_eq!(props["count"], Value::from(3i64));
        assert_eq!(props["count-visible"], Value::from(true));
        let (app, props) = launcher_entry(crate::desktop::FLATPAK_ID, 0);
        assert_eq!(app, "application://org.franko_mail.Franko.desktop");
        assert_eq!(props["count-visible"], Value::from(false));
    }
}
