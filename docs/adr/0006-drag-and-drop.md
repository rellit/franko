# 0006 – Drag & Drop

- **Status:** angenommen
- **Datum:** 2026-12-15
- **Meilenstein:** M01

## Kontext

Mails werden aus der Liste auf Ordner im Baum gezogen, mit Hervorhebung des Ziels; Dateien aus dem
Dateimanager werden ins Verfassen-Fenster gezogen. Ziehen aus der App ins Betriebssystem ist laut
Konzept nicht Teil von V1.

Spike: `spikes/dnd` (`ICED_TEST_BACKEND=tiny-skia cargo run -p spike-dnd`), headless mit `iced_test`.

## Ergebnisse

| Prüfung | Ergebnis |
| --- | --- |
| Drücken auf einer Listenzeile meldet die Zeile (`mouse_area::on_press`) | ok |
| Ziehen beginnt erst nach 4 px Bewegung (Klick bleibt Klick) | ok |
| Ziel meldet Betreten (`on_enter`), obwohl das Geister-Element per `stack` + `pin` direkt unter dem Zeiger liegt | ok – `stack` gibt den Zeiger nur weiter, wenn die obere Ebene keine Interaktion meldet |
| Hervorhebung des Ziels im Schnappschuss | ok |
| Loslassen über dem Ziel ergibt einen Drop, außerhalb keinen | ok |

`iced_drop` 0.2.62 (MIT, ca. 860 Zeilen) unterstützt Iced 0.14, verlangt aber Rust 1.90 (Franko: 1.88)
und zieht `iced_widget` mit `wgpu` fest an. Datei-Drop von außen liefert winit 0.30.13 als
`window::Event::FileHovered`/`FileDropped`/`FilesHoveredLeft` – unter **Windows, macOS und X11**. Das
Wayland-Backend von winit 0.30 meldet **keine** Datei-Drops (im Quelltext gibt es dort kein
`DroppedFile`).

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| A: `iced_drop` | fertiges Widget mit Drop-Zonen-Suche | höhere MSRV, zusätzliche Abhängigkeit für wenig Code, Kopie des gezogenen Widgets als Overlay | MIT |
| **B: eigene Lösung aus `mouse_area`, `stack`, `pin` und globaler Zeigerposition** | keine Abhängigkeit, volle Kontrolle über Schwelle, Geist, Hervorhebung, Mehrfachauswahl, Tastenmodifikatoren (Kopieren mit Strg) | etwas eigener Code (Zustandsautomat, ca. 150 Zeilen) | – |

## Entscheidung

Drag & Drop innerhalb der App ist **eigener Code (B)**: Drücken auf `mouse_area` der Zeile, globale
Zeigerposition und Loslassen über `event::listen_with`, Ziele melden `on_enter`/`on_exit`, das
Geister-Element liegt per `stack` + `pin` über allem. Dateien von außen kommen über die winit-Ereignisse
`FileHovered`/`FileDropped`.

## Folgen

- Unter Wayland gibt es keinen Datei-Drop von außen; dort bleibt der Knopf *Anhängen* (Dateidialog).
  Die Anwenderhilfe zum Verfassen nennt das. Wer Drop braucht, kann Franko über XWayland starten
  (`WAYLAND_DISPLAY=` leeren). Bei einem winit-Upgrade erneut prüfen.
- Der Zustandsautomat (gedrückt → ziehen → Ziel → Drop/Abbruch) ist reine Logik und bekommt
  Unit-Tests; die Ereignisweitergabe wird wie im Spike mit `iced_test` geprüft.
- Escape bricht ein Ziehen ab.
