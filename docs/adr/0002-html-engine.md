# 0002 – HTML-Engine: litehtml oder Blitz

- **Status:** angenommen – Blitz (Option B), MPL-2.0 für die Stylo-Familie freigegeben
- **Datum:** 2026-12-15, Entscheidung 2026-12-16
- **Meilenstein:** M01

## Kontext

Iced hat keine HTML-Engine. Lizenzverträglich sind zwei Kandidaten (Konzept, Risiken): **litehtml**
(C++, BSD-3-Clause; Rust-Anbindung `litehtml` 0.2.6, MIT) und **Blitz** (Rust: Stylo, Taffy, Parley;
`blitz-*` 0.3.0-beta.7, MIT/Apache-2.0, aber Stylo und Verwandte unter MPL-2.0). `iced_webview_v2`
0.1.12 (Apache-2.0) bindet beide als Iced-Widget an. Darstellung entscheidet über das größte Risiko des
Projekts; das Konzept sieht dafür einen Test mit ca. 200 echten Mails vor. Echte Mails aus privaten
Postfächern liegen dem Spike nicht vor – dieser Teil bleibt beim Maintainer (siehe unten).

Spike: `spikes/html` mit einem **synthetischen Korpus** aus sechs typischen Mails (`spikes/html/corpus`):
Newsletter im Tabellen-Layout mit `bgcolor`/`cellpadding`/`align`, Rechnung mit `<style>`-Tabelle,
Outlook-/Word-HTML mit MSO-Kommentaren und `<o:p>`, moderne Mail mit Flexbox/Grid/CSS-Variablen,
Antwortkette mit `blockquote`/`pre`/langen URLs, Mail mit `prefers-color-scheme` und `cid:`-Bild.
Beide Engines rendern offscreen in 700 px Breite in PNGs (litehtml: `pixbuf` mit tiny-skia; Blitz:
`blitz-paint` mit `anyrender_vello_cpu`).

```
cd spikes
ENGINE=litehtml OUT=/tmp/html cargo run --release -p spike-html
ENGINE=blitz    OUT=/tmp/html cargo run --release -p spike-html
CORPUS=/pfad/zu/eigenen/mails ENGINE=…  # eigene .html-Dateien
```

## Messwerte (Linux, Ryzen 7 5800X, Release, CPU-Rendering)

| Mail | litehtml Layout / Zeichnen | Blitz Layout / Zeichnen |
| --- | --- | --- |
| Newsletter (Tabellen) | 27 / 10 ms | 26 / 5 ms |
| Rechnung | 26 / 9 ms | 26 / 5 ms |
| Outlook-HTML | 26 / 10 ms | 28 / 3 ms |
| Flexbox/Grid/Variablen | 25 / 3 ms | 25 / 2 ms |
| Antwortkette | 32 / 9 ms | 26 / 3 ms |
| Dunkelmodus/Media | 26 / 2 ms | 25 / 2 ms |
| Speicher nach sechs Mails | +18 MiB | +17 MiB |

Die Layoutzeit beider Engines wird hier vom Aufbau der Schriftenverwaltung je Dokument bestimmt
(~25 ms); in der App wird sie einmal angelegt und wiederverwendet. Ziel „Mail aus dem Cache anzeigen
< 50 ms“ ist mit beiden erreichbar.

## Darstellung (Sichtprüfung der PNGs)

| Merkmal | litehtml | Blitz |
| --- | --- | --- |
| Tabellen-Layout, `bgcolor`, Rahmen | ok | ok |
| `align="center"` auf Tabellenzelle, `cellpadding` | **nicht beachtet** (600-px-Tabelle links, Zellen ohne Innenabstand) | ok |
| Outlook-/Word-HTML | ok | ok |
| Flexbox | ok | ok |
| CSS-Grid | **fehlt** (Karten untereinander statt 3 × 2; Höhe falsch berechnet) | ok |
| CSS-Variablen | ok (nach Vorverarbeitung) | ok |
| `box-shadow`, `border-radius` | Radius ok, Schatten fehlt | ok |
| Links | ohne Unterstreichung | wie im Browser |
| Höhenberechnung | teils zu groß (leerer Raum unter dem Inhalt) | genau |

## Bau, Lizenz, Reife

| | litehtml | Blitz |
| --- | --- | --- |
| Lizenzen im Abhängigkeitsbaum | MIT (Crate) + BSD-3-Clause (mitgebauter C++-Code) | **14 Crates unter MPL-2.0**: `stylo` (6 Teil-Crates), `cssparser`, `cssparser-macros`, `selectors`, `app_units`, `dtoa-short`, `to_shmem`, `to_shmem_derive`, `uluru` |
| Werkzeuge | C++-Compiler + CMake auf allen drei Plattformen | nur Rust |
| Mindest-Rust-Version | – (`iced_webview_v2`: 1.90) | 1.96 (Franko derzeit 1.88) |
| Reife | litehtml seit Jahren im Einsatz; Rust-Anbindung jung (0.2) | Beta, APIs ändern sich |
| Bauzeit des Spikes (beide zusammen, Release) | – | ca. 1,5 min auf 16 Kernen, überwiegend Stylo |

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| A: litehtml | permissiv, ausgereifte Engine, kleiner | C++-Toolchain im Build; kein Grid, keine Schatten, Lücken bei HTML-Attributen alter Newsletter | MIT + BSD-3-Clause |
| B: Blitz | deutlich treuere Darstellung (Grid, Attribute, Schatten), reines Rust | MPL-2.0 (14 Crates), Beta, MSRV 1.96, lange Bauzeit | MIT/Apache-2.0 + MPL-2.0 |
| C: beide hinter einem Trait, Auswahl beim Bauen | Austausch jederzeit möglich | doppelte Pflege, doppelter Test | wie A bzw. B |

## Entscheidungsvorlage

Die Engine wird in jedem Fall hinter einem eigenen Trait in `franko-html` gekapselt (Konzept,
Gegenmaßnahme), damit sie austauschbar bleibt.

- **Empfehlung: Blitz (B), wenn der Maintainer MPL-2.0 für die Stylo-Familie freigibt** und der Test mit
  den echten Mails das Bild aus dem synthetischen Korpus bestätigt. Begründung: Darstellungstreue ist
  das größte Risiko des Projekts, und Blitz liegt dort klar vorn. Die MPL-Pflichten (Quelltext der
  unveränderten MPL-Dateien verfügbar, Lizenztext im About-Dialog) sind für eine MIT-App erfüllbar.
  Folge: MSRV auf 1.96 anheben.
- **Ohne MPL-Freigabe: litehtml (A)**, ergänzt um eigene Vorverarbeitung für `align`/`cellpadding`
  (in Inline-CSS übersetzen) und mit der bekannten Grid-Lücke.

Bis zur Entscheidung blieb `deny.toml` unverändert (MPL-2.0 nicht erlaubt); in den Workspace kam
keine der beiden Engines.

## Entscheidung

Der Maintainer hat am 2026-12-16 **Blitz (B)** gewählt und **MPL-2.0 für die Stylo-Familie** freigegeben
(nur diese 14 Crates: `stylo`, `stylo_atoms`, `stylo_derive`, `stylo_dom`, `stylo_static_prefs`,
`stylo_traits`, `cssparser`, `cssparser-macros`, `selectors`, `app_units`, `dtoa-short`, `to_shmem`,
`to_shmem_derive`, `uluru`). Umsetzung in M05:

- `deny.toml` und `about.toml` erlauben MPL-2.0 gezielt pro Crate; jede weitere MPL-Crate braucht eine
  eigene Freigabe (z. B. `spellbook`, ADR 0008).
- Die Lizenztexte (MPL-2.0 eingeschlossen) stehen in der von `cargo about` erzeugten Liste für den
  About-Dialog; die MPL-Dateien bleiben unverändert und sind über crates.io im Quelltext verfügbar.
- Die Mindest-Rust-Version (1.98 seit M04) erfüllt Blitz' Anforderung (1.96).
- `franko-html` kapselt Blitz hinter dem Trait `HtmlRenderer`; ein litehtml-Adapter bliebe möglich.
- Blitz-Dokumente sind nicht `Send`: Sie leben in einem eigenen Render-Thread; die Oberfläche bekommt
  Maße, Kacheln (RGBA, 512 logische Pixel hoch) und Linkziele.
- Schriften: in der App die des Systems, in Tests nur die gebündelte Inter (gleiches Bild auf allen
  Plattformen; Snapshot-Vergleich mit Toleranz).

Der Test mit ca. 200 echten Mails (unten) steht noch aus und bleibt als Prüfung empfohlen; Befunde
gehen als Issues an Blitz bzw. in eigene Vorverarbeitung.

## Aufgabe für den Maintainer (offen, empfohlen)

1. Ca. 200 echte Mails (Newsletter, Rechnungen, Firmen-Mails) als `.html` in einen Ordner exportieren.
2. `CORPUS=<ordner> ENGINE=litehtml OUT=/tmp/html …` und dasselbe mit `ENGINE=blitz` ausführen.
3. Die PNG-Paare vergleichen; Ergebnis und MPL-Entscheidung hier eintragen, Status auf *angenommen*.

## Folgen

- Konzept, Bausteine-Tabelle: HTML-Zeile verweist auf dieses ADR.
- M04 (Lesen) wartet für die HTML-Ansicht auf die Entscheidung; Text-Mails sind davon unabhängig.
- Externe Inhalte (Bilder, Fonts) lädt keine der Engines selbst: Netz nur über Frankos eigenen
  Abrufer nach der Bilder-Regel (Konzept), `cid:`-Bilder kommen aus dem Cache.
