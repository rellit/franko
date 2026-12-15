# Ergebnisse der Spikes (M01)

Wegwerf-Code liegt in `spikes/` (eigener Workspace, nicht Teil von `cargo test --workspace`). Jeder
Spike endet in einem ADR oder einer Notiz.

| Spike | Ergebnis | Code |
| --- | --- | --- |
| HTML-Engine | [ADR 0002](../adr/0002-html-engine.md) – Entscheidungsvorlage | `spikes/html` |
| IMAP-Bibliothek | [ADR 0003](../adr/0003-imap-bibliothek.md) – eigene Sitzungsschicht auf `imap-proto` | `spikes/imap-lib` |
| Virtualisierte Liste | [ADR 0005](../adr/0005-virtualisierte-liste.md) – `scrollable` mit Abstandshaltern, 60 Bilder/s bei 100.000 Zeilen | `spikes/virtual-list` |
| Drag & Drop | [ADR 0006](../adr/0006-drag-and-drop.md) – eigener Code; kein Datei-Drop unter Wayland | `spikes/dnd` |
| Mehrfenster | Notiz unten | `crates/franko-app` (M00) |
| Editor | [ADR 0007](../adr/0007-editor.md) – farbige Markierung statt Wellenlinien, eigenes Kontextmenü | `spikes/editor` |
| Rechtschreib-APIs | [ADR 0008](../adr/0008-rechtschreibpruefung.md) – Entscheidungsvorlage (MPL-Frage) | `spikes/spell` |
| Krypto | [ADR 0009](../adr/0009-krypto.md) – rPGP + `cms`, Interop mit GnuPG/OpenSSL grün | `spikes/crypto` |
| Barrierefreiheit | Notiz unten | – |

Alle Spikes laufen mit `cd spikes && cargo run --release -p <name>`; Details im Kopf der jeweiligen
`main.rs`.

## Notiz: Mehrfenster

Bereits in M00 umgesetzt und getestet: Franko läuft als `iced::daemon` und öffnet das
Einstellungsfenster als zweites Fenster (`window::open`), beide Fenster lesen denselben Zustand
(`Franko`), `view(window_id)` wählt die Ansicht über eine Tabelle `Id → WindowKind`. Änderungen im
Einstellungsfenster (Farbschema) wirken sofort im Hauptfenster; Schließen des Hauptfensters beendet
die App, Schließen eines Nebenfensters nicht.

Für Mail- und Verfassen-Fenster folgt daraus:

- `WindowKind` bekommt Varianten `Mail(MessageId)` und `Compose(DraftId)`; mehrere gleichzeitig sind
  möglich.
- Jedes Fenster hält nur Verweise (IDs), die Daten liegen einmal im geteilten Zustand bzw. Cache.
- Tastenkürzel werden pro Fenster ausgewertet (`keyboard::listen` liefert keine Fenster-ID; der
  Fokus wird über `window::Event::Focused` mitgeführt).
- Offener Punkt für die Verfassen-Phase: ein Verfassen-Fenster mit ungesichertem Text darf beim
  Schließen des Hauptfensters nicht verloren gehen – Entwürfe werden laufend lokal gesichert (Konzept).

## Notiz: Barrierefreiheit (Stand Iced 0.14)

- Iced 0.14 und das zugehörige `iced_winit` 0.14.1 haben **keine AccessKit-Anbindung**; im Quelltext
  gibt es keine Verbindung zu den Barrierefreiheits-Schnittstellen der Betriebssysteme. Screenreader
  (NVDA, VoiceOver, Orca) sehen nur ein leeres Fenster.
- Was Franko selbst leisten kann und von Anfang an tut: vollständige Tastaturbedienung (Konzept,
  Tastenkürzel), sichtbarer Fokus, Kontraste aus den Design-Tokens, skalierbare Schriftgröße,
  Tooltips zu jedem Symbolknopf.
- Folge: Die Anwenderhilfe sagt offen, dass Screenreader in V1 nicht unterstützt werden. Bei jedem
  Iced-Upgrade wird der Stand erneut geprüft; kommt AccessKit in Iced, bekommen die eigenen Widgets
  (virtuelle Liste, Drag & Drop, Kontextmenü) Rollen und Beschriftungen.
