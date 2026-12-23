//! Fremde OpenPGP-Schlüssel regelmäßig aktualisieren (ADR 0023 §4): jeder angenommene Schlüssel
//! etwa alle 7 Tage, der Zeitpunkt je Schlüssel zufällig gestreut, einzeln und nacheinander.
//!
//! Reine Logik ohne Uhr und Zufall: Beides kommt von außen, damit Tests die Zeit vorgeben können.
//! Die Termine merkt sich die Schlüsselablage; die App fragt in Abständen nach dem nächsten
//! fälligen Schlüssel und ruft ihn ab.

/// Mittlerer Abstand zweier Aktualisierungen.
pub const INTERVAL: i64 = 7 * DAY;
/// Kürzester Abstand.
pub const MIN: i64 = 5 * DAY;
/// Längster Abstand.
pub const MAX: i64 = 9 * DAY;

const DAY: i64 = 24 * 3600;

/// Nächster Termin nach `now` (Unix-Sekunden). `spread` ist eine Zufallszahl aus `[0, 1)` und
/// legt den Termin gleichmäßig zwischen [`MIN`] und [`MAX`].
pub fn next_due(now: i64, spread: f64) -> i64 {
    let spread = if spread.is_finite() {
        spread.clamp(0.0, 1.0)
    } else {
        0.5
    };
    now + MIN + ((MAX - MIN) as f64 * spread) as i64
}

/// Ein Schlüssel, der aktualisiert werden kann.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub fingerprint: String,
    /// Adresse, unter der der Schlüssel angenommen ist (für WKD).
    pub email: String,
    /// Kam der Schlüssel aus dem Web Key Directory? Dann wieder dort, sonst nach Fingerabdruck.
    pub via_wkd: bool,
    /// Fällig ab (Unix-Sekunden).
    pub due: i64,
}

/// Wählt den nächsten Schlüssel und sorgt dafür, dass höchstens eine Anfrage gleichzeitig läuft.
#[derive(Debug, Default)]
pub struct Refresher {
    running: Option<String>,
}

impl Refresher {
    /// Der am längsten fällige Schlüssel – keiner, solange eine Anfrage läuft oder nichts fällig
    /// ist. Der gewählte gilt als laufend bis [`Refresher::finish`].
    pub fn start(&mut self, candidates: &[Candidate], now: i64) -> Option<Candidate> {
        if self.running.is_some() {
            return None;
        }
        let next = candidates
            .iter()
            .filter(|c| c.due <= now)
            .min_by(|a, b| a.due.cmp(&b.due).then(a.fingerprint.cmp(&b.fingerprint)))?
            .clone();
        self.running = Some(next.fingerprint.clone());
        Some(next)
    }

    /// Die laufende Anfrage ist fertig (mit oder ohne Ergebnis).
    pub fn finish(&mut self, fingerprint: &str) {
        if self.running.as_deref() == Some(fingerprint) {
            self.running = None;
        }
    }

    pub fn running(&self) -> Option<&str> {
        self.running.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(fpr: &str, due: i64) -> Candidate {
        Candidate {
            fingerprint: fpr.into(),
            email: format!("{fpr}@example.org"),
            via_wkd: false,
            due,
        }
    }

    #[test]
    fn due_dates_are_spread_around_a_week() {
        let now = 1_800_000_000;
        assert_eq!(next_due(now, 0.0), now + MIN);
        assert_eq!(next_due(now, 0.5), now + INTERVAL);
        assert!(next_due(now, 0.999_999) <= now + MAX);
        // Unsinnige Zufallszahlen bleiben im Rahmen.
        assert_eq!(next_due(now, -3.0), now + MIN);
        assert_eq!(next_due(now, 7.0), now + MAX);
        assert_eq!(next_due(now, f64::NAN), now + INTERVAL);
        // Verschiedene Zufallszahlen streuen die Termine.
        let dues: std::collections::BTreeSet<i64> = (0..10)
            .map(|i| next_due(now, f64::from(i) / 10.0))
            .collect();
        assert_eq!(dues.len(), 10);
    }

    #[test]
    fn one_at_a_time_oldest_due_first() {
        let now = 1_800_000_000;
        let list = [
            candidate("C", now - 10),
            candidate("A", now - 100),
            candidate("B", now + 3600),
        ];
        let mut r = Refresher::default();
        let first = r.start(&list, now).unwrap();
        assert_eq!(first.fingerprint, "A", "am längsten fällig zuerst");
        assert_eq!(r.running(), Some("A"));
        assert_eq!(
            r.start(&list, now),
            None,
            "höchstens eine Anfrage gleichzeitig"
        );
        r.finish("C");
        assert_eq!(
            r.start(&list, now),
            None,
            "falscher Abschluss beendet nichts"
        );
        r.finish("A");
        // Die Ablage hat A neu terminiert; jetzt ist C dran, B noch nicht.
        let list = [
            candidate("C", now - 10),
            candidate("A", next_due(now, 0.3)),
            candidate("B", now + 3600),
        ];
        assert_eq!(r.start(&list, now).unwrap().fingerprint, "C");
        r.finish("C");
        let list = [
            candidate("C", next_due(now, 0.6)),
            candidate("A", next_due(now, 0.3)),
            candidate("B", now + 3600),
        ];
        assert_eq!(r.start(&list, now), None, "nichts fällig");
        assert_eq!(
            r.start(&list, now + 3600).unwrap().fingerprint,
            "B",
            "eine Stunde später ist B fällig"
        );
    }
}
