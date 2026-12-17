//! Protokoll mit `tracing`.
//!
//! Die Protokolldatei liegt im Datenverzeichnis (`logs/franko.<datum>.log`), wird täglich
//! gewechselt und hält sieben Dateien vor. Inhalte von Mails, Passwörter und Tokens gehören nie
//! ins Protokoll; Adressen nur gekürzt (siehe CLAUDE.md, „Logging“).
//!
//! Ausführlichkeit über `FRANKO_LOG` (Syntax wie `RUST_LOG`); sonst nach der Einstellung
//! „Protokoll“ (Normal: `info`, Ausführlich: `debug`), zur Laufzeit umschaltbar.

use std::path::Path;
use std::sync::OnceLock;

use franko_core::settings::LogLevel;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::util::SubscriberInitExt as _;
use tracing_subscriber::{EnvFilter, Registry, reload};

/// Umgebungsvariable für den Filter.
pub const LOG_ENV: &str = "FRANKO_LOG";

/// Default-Filter: eigene Crates auf `info`, laute Grafik-Crates leiser.
pub const DEFAULT_FILTER: &str =
    "info,wgpu_core=warn,wgpu_hal=warn,naga=warn,iced_wgpu=warn,cosmic_text=warn,sctk=warn";

/// Filter für „Ausführlich“: eigene Crates auf `debug`, Grafik und Netzwerkbibliotheken leiser.
pub const VERBOSE_FILTER: &str = "debug,wgpu_core=warn,wgpu_hal=warn,naga=warn,iced_wgpu=warn,\
     cosmic_text=warn,sctk=warn,iced_winit=info,winit=info,zbus=info,rustls=info,h2=info,\
     hyper=info,hyper_util=info,reqwest=info,tokio_util=info";

/// Griff zum Umschalten; fehlt, wenn `FRANKO_LOG` gesetzt ist (die Umgebung hat Vorrang).
static RELOAD: OnceLock<reload::Handle<EnvFilter, Registry>> = OnceLock::new();

fn filter_for(level: LogLevel) -> EnvFilter {
    EnvFilter::new(match level {
        LogLevel::Normal => DEFAULT_FILTER,
        LogLevel::Verbose => VERBOSE_FILTER,
    })
}

/// Ausführlichkeit umstellen (Einstellungen → Erweitert).
pub fn set_level(level: LogLevel) {
    if let Some(handle) = RELOAD.get()
        && let Err(e) = handle.reload(filter_for(level))
    {
        tracing::warn!(error = %e, "Protokoll nicht umgestellt");
    }
}

/// Richtet das Protokoll ein. Der zurückgegebene Guard muss bis Programmende leben.
pub fn init(log_dir: &Path) -> Option<WorkerGuard> {
    let from_env = EnvFilter::try_from_env(LOG_ENV).ok();
    let fixed = from_env.is_some();
    let (filter, handle) =
        reload::Layer::new(from_env.unwrap_or_else(|| filter_for(LogLevel::Normal)));
    if !fixed {
        let _ = RELOAD.set(handle);
    }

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
