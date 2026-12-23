//! Gemeinsame Hilfen der UI-Tests: Tasks nebenläufig ausführen, Konto gegen den Mock-Server,
//! Snapshots als PNG.
#![allow(clippy::unwrap_used, clippy::expect_used, dead_code)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use franko_app::app::{BootConfig, Franko, Message};
use franko_app::sync::CacheLocation;
use franko_app::theme::Tokens;
use franko_core::account::{Account, AccountId, Identity, Protocol, Security, ServerConfig};
use franko_core::secret::Secret;
use franko_core::settings::Settings;
use franko_net::fingerprint;
use franko_net::testing::cert;
use franko_secrets::{MemoryStore, SecretKey, SecretStore};
use futures::StreamExt as _;
use iced::Task;
use iced_test::Simulator;
use tokio::sync::mpsc;

pub const PASSWORD: &str = "franko-test";

/// Höchstwartezeit von [`Harness::until`] und [`Harness::eventually`]. Großzügig, weil die
/// Windows-Runner der CI zeitweise sehr langsam sind; ein Hänger schlägt trotzdem fehl.
const DEADLINE: Duration = Duration::from_secs(30);

/// Führt Tasks nebenläufig aus (Engines liefern endlos Ereignisse) und reicht ihre Nachrichten
/// an die App weiter.
pub struct Harness {
    pub rt: tokio::runtime::Runtime,
    pub app: Franko,
    tx: mpsc::UnboundedSender<Message>,
    rx: mpsc::UnboundedReceiver<Message>,
    /// Links, die die App im Browser öffnen wollte (Tests öffnen keinen Browser).
    pub opened: Vec<String>,
}

impl Harness {
    pub fn boot(app: Franko, rt: tokio::runtime::Runtime) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let (app, task) = app.boot();
        let h = Self {
            rt,
            app,
            tx,
            rx,
            opened: Vec::new(),
        };
        h.spawn(task);
        h
    }

    pub fn spawn(&self, task: Task<Message>) {
        let Some(mut stream) = iced_runtime::task::into_stream(task) else {
            return;
        };
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            while let Some(action) = stream.next().await {
                if let iced_runtime::Action::Output(m) = action {
                    let _ = tx.send(m);
                }
            }
        });
    }

    pub fn send(&mut self, message: Message) {
        if let Message::OpenLink(url) = &message {
            self.opened.push(url.clone());
            return;
        }
        let task = self.app.update(message);
        self.spawn(task);
    }

    /// Arbeitet Nachrichten ab, bis `done` stimmt.
    pub fn until(&mut self, what: &str, done: impl Fn(&Franko) -> bool) {
        let deadline = Instant::now() + DEADLINE;
        while !done(&self.app) {
            let left = deadline.saturating_duration_since(Instant::now());
            let rx = &mut self.rx;
            let m = self
                .rt
                .block_on(async { tokio::time::timeout(left, rx.recv()).await })
                .unwrap_or_else(|_| panic!("Zeitüberschreitung: {what}\n{}", describe(&self.app)))
                .expect("Kanal offen");
            self.send(m);
        }
    }

    /// Wie [`Harness::until`], prüft aber auch ohne neue Nachrichten regelmäßig (für Zustände
    /// außerhalb der App, z. B. Flags am Server).
    pub fn eventually(&mut self, what: &str, done: impl Fn(&Franko) -> bool) {
        let deadline = Instant::now() + DEADLINE;
        while !done(&self.app) {
            assert!(
                Instant::now() < deadline,
                "Zeitüberschreitung: {what}\n{}",
                describe(&self.app)
            );
            let rx = &mut self.rx;
            let next = self.rt.block_on(async {
                tokio::time::timeout(Duration::from_millis(50), rx.recv()).await
            });
            if let Ok(Some(m)) = next {
                self.send(m);
            }
        }
    }

    pub fn main_ui(&self) -> Simulator<'_, Message> {
        let tokens = Tokens::bundled().unwrap();
        Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (1440.0, 900.0),
            self.app.main_view(),
        )
    }
}

/// Zustand der Liste für die Meldung einer Zeitüberschreitung: Was die CI zeigt, muss reichen,
/// um einen Hänger zu verstehen.
pub fn describe(app: &Franko) -> String {
    let l = &app.list;
    let rows: Vec<String> = l
        .ids
        .iter()
        .map(|id| match l.rows.get(id) {
            Some(r) => format!(
                "{id} {:?} Ordner {:?} seen={}",
                r.subject_text, r.folder, r.seen
            ),
            None => format!("{id} (Zeile fehlt)"),
        })
        .collect();
    format!(
        "Liste: Quelle {:?}, geladen {}, lädt {}, veraltet {}, Zeilen ausstehend {}, Generation {}, \
         Ladevorgänge {}, gewählt {:?}, Vorschau {:?}, Hinweis {:?}\n  {}",
        l.source,
        l.loaded,
        l.loading,
        l.stale,
        l.rows_pending,
        l.generation,
        l.loads,
        l.selected,
        app.preview.as_ref().map(|r| r.id),
        app.toast.as_ref().map(|t| t.text.as_str()),
        rows.join("\n  ")
    )
}

pub fn save_snapshot(app: &Franko, ui: &mut Simulator<'_, Message>, name: &str) {
    let Some(dir) = std::env::var_os("FRANKO_SNAPSHOT_DIR") else {
        return;
    };
    let snapshot = ui.snapshot(&app.ui().p.iced_theme()).unwrap();
    let _ = snapshot.matches_image(std::path::Path::new(&dir).join(format!("{name}.png")));
}

pub fn account(port: u16) -> Account {
    let mut imap = ServerConfig::new(Protocol::Imap);
    imap.host = "localhost".into();
    imap.port = port;
    imap.security = Security::Tls;
    imap.username = "tim@example.org".into();
    // Wie nach „Diesem Zertifikat vertrauen“ im Assistenten.
    imap.trusted_certs = vec![fingerprint(&cert("server-a"))];
    let mut a = Account {
        id: AccountId::from_random([9; 8]),
        display_name: "Privat".into(),
        imap,
        ..Account::default()
    };
    a.identities.push(Identity {
        name: "Tim".into(),
        address: "tim@example.org".into(),
        reply_to: None,
        ..Identity::default()
    });
    a
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

pub fn app(account: &Account, secrets: &Arc<MemoryStore>, cache: CacheLocation) -> Franko {
    let mut settings = Settings::default();
    settings.upsert_account(account.clone());
    Franko::new(BootConfig {
        tokens: Tokens::bundled().unwrap(),
        settings,
        settings_path: None,
        started: Instant::now(),
        startup_probe: false,
        locale: Some("de-DE".into()),
        secrets: Some(secrets.clone()),
        cache,
    })
    .unwrap()
}

pub fn secrets_with(account: &Account, password: &str) -> Arc<MemoryStore> {
    let secrets = Arc::new(MemoryStore::default());
    secrets
        .set(
            &SecretKey::new(account.id.clone(), Protocol::Imap),
            "Privat",
            &Secret::new(password),
        )
        .unwrap();
    secrets
}

/// Schreibt den Snapshot als PNG und gibt den Pfad zurück (der Simulator hängt den
/// Renderer-Namen an den Dateinamen an).
pub fn write_png(
    snapshot: &iced_test::simulator::Snapshot,
    dir: &std::path::Path,
    stem: &str,
) -> std::path::PathBuf {
    let find = || {
        std::fs::read_dir(dir).ok().and_then(|entries| {
            entries.filter_map(Result::ok).map(|e| e.path()).find(|p| {
                p.extension().is_some_and(|e| e == "png")
                    && p.file_stem()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| s.starts_with(&format!("{stem}-")))
            })
        })
    };
    if let Some(old) = find() {
        std::fs::remove_file(old).unwrap();
    }
    snapshot
        .matches_image(dir.join(format!("{stem}.png")))
        .unwrap();
    find().expect("Snapshot geschrieben")
}

/// Liest ein PNG (vom Simulator geschrieben) als RGBA.
pub fn image_rgba(path: &std::path::Path) -> (u32, u32, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}
