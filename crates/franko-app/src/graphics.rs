//! Neustart mit Software-Darstellung, wenn die Grafik beim Start versagt.
//!
//! Iced weicht nur auf Software aus, wenn es keinen passenden Grafikadapter findet. Meldet sich
//! einer und scheitert erst beim Einrichten der Fensterfläche (so auf virtuellen Maschinen mit
//! Windows ARM64), bricht `wgpu` mit einer Panik ab. Im selben Prozess lässt sich die
//! Ereignisschleife nicht noch einmal anlegen, deshalb startet Franko sich dann selbst neu.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Context as _;

/// Variable, mit der Iced die Darstellung wählt.
const BACKEND: &str = "ICED_BACKEND";
const SOFTWARE: &str = "tiny-skia";

static FIRST_FRAME: AtomicBool = AtomicBool::new(false);

/// Das erste Bild ist da: Ab jetzt ist die Grafik in Ordnung, spätere Fehler sind Abstürze.
pub fn first_frame() {
    FIRST_FRAME.store(true, Ordering::Relaxed);
}

/// Führt die Oberfläche aus und startet Franko mit Software-Darstellung neu, wenn die Grafik
/// vor dem ersten Bild versagt. Wer die Darstellung selbst gewählt hat, behält sie.
pub fn with_fallback(ui: impl FnOnce() -> anyhow::Result<()>) -> anyhow::Result<()> {
    let may_restart = std::env::var_os(BACKEND).is_none();
    guard(
        ui,
        || may_restart && !FIRST_FRAME.load(Ordering::Relaxed),
        restart,
    )
}

fn guard(
    ui: impl FnOnce() -> anyhow::Result<()>,
    may_restart: impl FnOnce() -> bool,
    restart: impl FnOnce() -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    // Nach einer Panik wird vom Zustand der Oberfläche nichts mehr benutzt.
    match catch_unwind(AssertUnwindSafe(ui)) {
        Ok(result) => result,
        Err(panic) if is_graphics_failure(&*panic) && may_restart() => {
            tracing::warn!("Grafik lässt sich nicht einrichten, Neustart mit Software-Darstellung");
            restart()
        }
        Err(panic) => resume_unwind(panic),
    }
}

/// Paniken aus `wgpu` (Standardbehandlung von Fehlern) und aus `iced_wgpu` beim Anlegen der
/// Fensterfläche.
fn is_graphics_failure(panic: &(dyn Any + Send)) -> bool {
    let text = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or_default();
    text.starts_with("wgpu error") || text.starts_with("Create surface")
}

/// Wartet auf den neuen Prozess, damit Aufrufer dessen Ergebnis sehen.
fn restart() -> anyhow::Result<()> {
    let status = Command::new(std::env::current_exe().context("Eigenen Programmpfad ermitteln")?)
        .args(std::env::args_os().skip(1))
        .env(BACKEND, SOFTWARE)
        .status()
        .context("Neustart mit Software-Darstellung")?;
    anyhow::ensure!(status.success(), "Software-Darstellung: {status}");
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::cell::Cell;

    use super::*;

    const SURFACE: &str = "wgpu error: Validation Error\n\nCaused by:\n  In Surface::configure\n    Invalid surface\n";

    #[test]
    fn a_graphics_failure_restarts_once() {
        let restarts = Cell::new(0);
        let restart = || {
            restarts.set(restarts.get() + 1);
            Ok(())
        };
        guard(|| panic!("{SURFACE}"), || true, restart).unwrap();
        assert_eq!(restarts.get(), 1);
        guard(|| Ok(()), || true, || panic!("kein Neustart ohne Fehler")).unwrap();
    }

    #[test]
    fn other_panics_and_later_failures_stay_crashes() {
        let crash = |text: &'static str, may: bool| {
            catch_unwind(|| guard(|| panic!("{text}"), || may, || Ok(()))).is_err()
        };
        assert!(crash("index out of bounds", true));
        assert!(crash(SURFACE, false), "nach dem ersten Bild oder gewählt");
        assert!(!crash(SURFACE, true));
    }

    #[test]
    fn a_failing_restart_is_an_error() {
        let r = guard(
            || panic!("{SURFACE}"),
            || true,
            || anyhow::bail!("exit code: 101"),
        );
        assert!(r.is_err());
    }
}
