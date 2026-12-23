//! Übergabe von `mailto:`-Links an ein schon laufendes Franko (ADR 0024).
//!
//! Klickt man im Browser auf eine Adresse, startet das System `franko mailto:…`. Läuft Franko
//! schon, reicht der neue Prozess den Link weiter und beendet sich; sonst startet er normal.
//! Der Weg ist lokal und gehört zum Profil: unter Linux und macOS ein Unix-Socket im
//! Datenordner (nur für den Nutzer lesbar), unter Windows eine Named Pipe. Angenommen wird nur
//! ein `mailto:`-Link, und der öffnet nur ein Verfassen-Fenster.

use std::path::{Path, PathBuf};
use std::time::Duration;

use franko_core::mailto;
use iced::futures::{SinkExt as _, Stream, channel::mpsc::Sender};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};

/// So lange wartet jede Seite auf die andere.
const LIMIT: Duration = Duration::from_secs(2);
/// Bestätigung des laufenden Franko.
const OK: &[u8] = b"ok\n";

/// Der `mailto:`-Link aus den Programmargumenten.
pub fn link(args: impl Iterator<Item = std::ffi::OsString>) -> Option<String> {
    args.filter_map(|a| a.into_string().ok())
        .find(|a| mailto::is_mailto(a) && a.len() <= mailto::MAX_LEN)
}

/// Reicht den Link an ein laufendes Franko mit demselben Profil weiter. `false`: Es läuft
/// keins (oder es antwortet nicht).
pub fn hand_over(data_dir: &Path, url: &str) -> bool {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return false;
    };
    rt.block_on(async {
        tokio::time::timeout(LIMIT, async {
            let stream = platform::connect(data_dir).await?;
            offer(stream, url).await
        })
        .await
        .is_ok_and(|r| r.is_ok())
    })
}

async fn offer(mut stream: impl AsyncRead + AsyncWrite + Unpin, url: &str) -> std::io::Result<()> {
    // Eine Zeile; `mailto:`-Links enthalten keine Umbrüche (sie wären kodiert).
    let line = url.replace(['\r', '\n'], "") + "\n";
    stream.write_all(line.as_bytes()).await?;
    stream.flush().await?;
    let mut answer = [0u8; OK.len()];
    stream.read_exact(&mut answer).await?;
    if answer == OK {
        Ok(())
    } else {
        Err(std::io::ErrorKind::InvalidData.into())
    }
}

/// Liest einen Link und bestätigt ihn.
async fn accept(mut stream: impl AsyncRead + AsyncWrite + Unpin) -> Option<String> {
    let read = async {
        let mut data = Vec::new();
        let mut buf = [0u8; 4096];
        while !data.ends_with(b"\n") {
            let n = stream.read(&mut buf).await.ok()?;
            if n == 0 || data.len() + n > mailto::MAX_LEN + 1 {
                return None;
            }
            data.extend_from_slice(&buf[..n]);
        }
        let url = String::from_utf8(data).ok()?.trim_end().to_owned();
        if !mailto::is_mailto(&url) {
            return None;
        }
        stream.write_all(OK).await.ok()?;
        stream.flush().await.ok()?;
        Some(url)
    };
    tokio::time::timeout(LIMIT, read).await.ok().flatten()
}

/// Links, die andere Starts von Franko übergeben (für `Subscription::run_with`).
#[allow(clippy::ptr_arg)] // `run_with` verlangt genau `&PathBuf`.
pub fn links(data_dir: &PathBuf) -> impl Stream<Item = String> + use<> {
    let dir = data_dir.clone();
    iced::stream::channel(4, async move |out: Sender<String>| {
        if let Err(e) = platform::serve(&dir, out).await {
            tracing::warn!(error = %e, "Übergabe von mailto-Links nicht möglich");
        }
        std::future::pending::<()>().await;
    })
}

#[cfg(unix)]
mod platform {
    use super::*;
    use tokio::net::{UnixListener, UnixStream};

    fn socket(data_dir: &Path) -> PathBuf {
        data_dir.join("franko.sock")
    }

    pub async fn connect(data_dir: &Path) -> std::io::Result<UnixStream> {
        UnixStream::connect(socket(data_dir)).await
    }

    /// Öffnet den Socket. Ein liegen gebliebener (Absturz) wird ersetzt, ein lebender nicht.
    pub async fn bind(data_dir: &Path) -> std::io::Result<UnixListener> {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::create_dir_all(data_dir)?;
        let path = socket(data_dir);
        let listener = match UnixListener::bind(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                if UnixStream::connect(&path).await.is_ok() {
                    return Err(e);
                }
                std::fs::remove_file(&path)?;
                UnixListener::bind(&path)?
            }
            other => other?,
        };
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        Ok(listener)
    }

    pub async fn serve(data_dir: &Path, mut out: Sender<String>) -> std::io::Result<()> {
        let listener = bind(data_dir).await?;
        loop {
            let (stream, _) = listener.accept().await?;
            if let Some(url) = accept(stream).await {
                let _ = out.send(url).await;
            }
        }
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::hash::{DefaultHasher, Hash as _, Hasher as _};
    use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient, ServerOptions};

    /// Je Profil ein eigener Name.
    fn pipe(data_dir: &Path) -> String {
        let mut h = DefaultHasher::new();
        data_dir.hash(&mut h);
        format!(r"\\.\pipe\franko-{:016x}", h.finish())
    }

    pub async fn connect(data_dir: &Path) -> std::io::Result<NamedPipeClient> {
        ClientOptions::new().open(pipe(data_dir))
    }

    pub async fn serve(data_dir: &Path, mut out: Sender<String>) -> std::io::Result<()> {
        let name = pipe(data_dir);
        // Nur lokal (Vorgabe von tokio); schreiben darf nur, wer Franko gestartet hat.
        let mut server = ServerOptions::new()
            .first_pipe_instance(true)
            .create(&name)?;
        loop {
            server.connect().await?;
            let stream = server;
            // Die nächste Instanz steht bereit, bevor diese antwortet.
            server = ServerOptions::new().create(&name)?;
            if let Some(url) = accept(stream).await {
                let _ = out.send(url).await;
            }
        }
    }
}

#[cfg(not(any(unix, windows)))]
mod platform {
    use super::*;

    pub async fn connect(_: &Path) -> std::io::Result<tokio::io::DuplexStream> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    pub async fn serve(_: &Path, _: Sender<String>) -> std::io::Result<()> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use iced::futures::StreamExt as _;

    use super::*;

    #[test]
    fn only_mailto_links_count() {
        let args = |list: &[&str]| link(list.iter().map(std::ffi::OsString::from));
        assert_eq!(
            args(&["franko", "--x", "MailTo:a@b.de"]).unwrap(),
            "MailTo:a@b.de"
        );
        assert_eq!(args(&["franko", "https://b.de", "/etc/passwd"]), None);
    }

    #[test]
    fn a_running_franko_takes_the_link() {
        let dir = std::env::temp_dir().join(format!("franko-instanz-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!hand_over(&dir, "mailto:a@example.org"), "keins läuft");
        // Liegen gebliebener Socket nach einem Absturz.
        #[cfg(unix)]
        drop(std::os::unix::net::UnixListener::bind(dir.join("franko.sock")).unwrap());
        assert!(!hand_over(&dir, "mailto:a@example.org"));

        let rt = tokio::runtime::Runtime::new().unwrap();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let d = dir.clone();
        rt.spawn(async move {
            let mut links = std::pin::pin!(links(&d));
            while let Some(url) = links.next().await {
                let _ = tx.send(url);
            }
        });
        let start = std::time::Instant::now();
        while !hand_over(&dir, "mailto:a@example.org?subject=x") {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            rx.blocking_recv().unwrap(),
            "mailto:a@example.org?subject=x"
        );
        assert!(!hand_over(&dir, "https://example.org"), "nur mailto");
        assert!(hand_over(&dir, "mailto:b@example.org"), "danach weiter");
        assert_eq!(rx.blocking_recv().unwrap(), "mailto:b@example.org");
        drop(rt);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
