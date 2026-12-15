// Unter Windows kein Konsolenfenster im Release-Build.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    let started = std::time::Instant::now();
    match franko_app::run(started) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!(error = format!("{e:#}"), "Franko beendet sich mit Fehler");
            eprintln!("Franko: {e:#}");
            std::process::ExitCode::FAILURE
        }
    }
}
