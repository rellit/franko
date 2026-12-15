//! Protokoll mit `tracing`.
//!
//! Die Protokolldatei liegt im Datenverzeichnis (`logs/franko.<datum>.log`), wird täglich
//! gewechselt und hält sieben Dateien vor. Inhalte von Mails, Passwörter und Tokens gehören nie
//! ins Protokoll; Adressen nur gekürzt (siehe CLAUDE.md, „Logging“).
//!
//! Ausführlichkeit über `FRANKO_LOG` (Syntax wie `RUST_LOG`), Default `info`.

use std::path::Path;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::util::SubscriberInitExt as _;

/// Umgebungsvariable für den Filter.
pub const LOG_ENV: &str = "FRANKO_LOG";

/// Default-Filter: eigene Crates auf `info`, laute Grafik-Crates leiser.
pub const DEFAULT_FILTER: &str =
    "info,wgpu_core=warn,wgpu_hal=warn,naga=warn,iced_wgpu=warn,cosmic_text=warn,sctk=warn";

/// Richtet das Protokoll ein. Der zurückgegebene Guard muss bis Programmende leben.
pub fn init(log_dir: &Path) -> Option<WorkerGuard> {
    let filter =
        EnvFilter::try_from_env(LOG_ENV).unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER));

    let file = std::fs::create_dir_all(log_dir).ok().and_then(|()| {
        tracing_appender::rolling::Builder::new()
            .rotation(tracing_appender::rolling::Rotation::DAILY)
            .filename_prefix("franko")
            .filename_suffix("log")
            .max_log_files(7)
            .build(log_dir)
            .ok()
    });

    match file {
        Some(appender) => {
            let (writer, guard) = tracing_appender::non_blocking(appender);
            let file_layer = tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(writer);
            let _ = tracing_subscriber::registry()
                .with(filter)
                .with(file_layer)
                .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
                .try_init();
            Some(guard)
        }
        None => {
            let _ = tracing_subscriber::registry()
                .with(filter)
                .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
                .try_init();
            tracing::warn!(dir = %log_dir.display(), "Protokolldatei kann nicht angelegt werden");
            None
        }
    }
}
