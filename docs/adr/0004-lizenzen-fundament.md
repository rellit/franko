# 0004 – Lizenzfunde im Fundament: Plattformpfade und CC0 in wgpu

- **Status:** vorgeschlagen – umgesetzt, Bestätigung durch den Maintainer offen (CC0-Ausnahme)
- **Datum:** 2026-12-15
- **Meilenstein:** M00

## Kontext

`cargo deny check` gegen die echten Abhängigkeiten aus M00 hat zwei Funde ergeben, die die
Lizenz-Policy (CLAUDE.md, „Harte Regeln“; Konzept, „Lizenz-Policy“) berühren:

1. **`directories` → `dirs-sys` → `option-ext` (MPL-2.0).** CLAUDE.md und M00 nennen `directories`
   für die Plattformpfade. MPL-2.0 ist nur nach Einzelfreigabe erlaubt, die es nicht gibt.
2. **`iced` → `wgpu` → `naga` → `hexf-parse` (CC0-1.0).** CC0 steht weder auf der Erlaubt- noch auf
   der Verboten-Liste. Ohne `wgpu` bliebe nur der Software-Renderer `tiny-skia`.

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| A1: `directories` + MPL-Ausnahme für `option-ext` | wie im Konzept genannt | MPL ohne Freigabe; zudem passen `ProjectDirs` nicht zur Pfadtabelle der Hilfe (`%APPDATA%\rellit\Franko\config` statt `%APPDATA%\Franko`) | MPL-2.0 |
| **A2: `etcetera` (Basisverzeichnisse) + eigene Zuordnung** | permissiv, leichtgewichtig, Windows über Known Folders; Pfade exakt wie in der Hilfe | eine Zeile Abweichung vom Konzepttext | MIT OR Apache-2.0 |
| A3: eigene Implementierung über Umgebungsvariablen | keine Abhängigkeit | Known Folders unter Windows nur über `unsafe`/`windows-sys`, mehr eigener Code | – |
| **B1: CC0-1.0 gezielt für `hexf-parse` zulassen** | GPU-Rendering bleibt; CC0 ist eine Gemeinfreiheits-Widmung ohne Copyleft und ohne Pflichten, mit MIT-Distribution vereinbar | eine Lizenz mehr in der Liste | CC0-1.0 |
| B2: nur `tiny-skia` (ohne `wgpu`) | keine Ausnahme | Software-Rendering, Zielwerte (100.000 Zeilen flüssig) kaum erreichbar | – |
| B3: CC0-1.0 global erlauben | einfach | weicht die Policy breiter auf als nötig | CC0-1.0 |

## Entscheidung

Plattformpfade über **`etcetera`** mit eigener Zuordnung (A2); **CC0-1.0 als Einzelausnahme nur für
`hexf-parse`** in `deny.toml` und `about.toml` (B1). B1 braucht die Bestätigung des Maintainers; bis
dahin ist es so umgesetzt, damit CI und `cargo deny check` grün sind.

## Folgen

- `crates/franko-app/src/paths.rs`: Zuordnung je Plattform, getestet gegen die Tabelle in
  `erste-schritte/installation.md`. Für macOS liegt der Datenbank-Cache (mit Offline-Warteschlange)
  bewusst in `~/Library/Application Support/Franko`, nicht in `~/Library/Caches` – macOS darf
  `Caches` jederzeit leeren, das wäre für nicht abgespielte Aktionen ein Datenverlust. Die Hilfe ist
  entsprechend angepasst.
- `FRANKO_PROFILE_DIR` legt alle Verzeichnisse unter einen Ordner (Tests, tragbare Nutzung).
- `deny.toml`: `exceptions = [{ allow = ["CC0-1.0"], crate = "hexf-parse" }]`; `about.toml`:
  `[hexf-parse] accepted = ["CC0-1.0"]`. Die Lizenzliste im About-Dialog führt CC0 mit auf.
- Konzept: Bausteine-Tabelle (`etcetera`) und Lizenz-Policy (CC0 als Einzelfreigabe) nachgezogen.
