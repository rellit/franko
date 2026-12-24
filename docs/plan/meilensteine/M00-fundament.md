# M00 – Fundament

**Ziel:** Ein leeres Franko-Fenster mit dem Drei-Bereiche-Layout und dem Petrol-Theme startet auf Windows, Linux und macOS; CI, Lizenzcheck und Pages laufen.

**Voraussetzungen:** keine · **Konzept:** Technische Architektur, Lizenzen und About-Dialog, Designvorschlag

## Umfang

- Cargo-Workspace nach `CLAUDE.md` (Crates zunächst mit leeren Modulen), `rust-version`, Edition 2024.
- `franko-app`: Iced-0.14-Anwendung über `iced::daemon` (Mehrfenster vorbereitet), statisches Drei-Bereiche-Layout mit Platzhaltern (Ordnerleiste, Aktionsleiste, Liste, Vorschau) nach `docs/design/screens/franko-hauptfenster-hell.png`.
- Theme-Modul aus `docs/design/tokens.json` (hell/dunkel, folgt dem System), Inter mitliefern, Lucide-Icons als SVG.
- Plattformpfade über `directories` (Einstellungen, Cache, Daten) so wählen, dass sie zur Tabelle in `site/src/content/docs/erste-schritte/installation.mdx` passen, oder die Seite anpassen; Einstellungsdatei TOML mit Versionsfeld.
- Logging mit `tracing`, Log-Datei im Datenverzeichnis, ohne Inhalte.
- CI (`.github/workflows/ci.yml`) aktiv; `deny.toml` und `about.toml` gegen echte Abhängigkeiten validieren; `cargo about` erzeugt `target/licenses.html`.
- Pages-Workflow einmal erfolgreich durchlaufen lassen (Repo-Einstellung „Pages: GitHub Actions“).

## Nicht im Umfang

Netzwerk, Konten, echte Daten.

## Abnahmekriterien

- [x] `cargo run -p franko-app` öffnet ein Fenster mit Ordnerleiste links, Aktionsleiste, Liste und Vorschau in den Farben der Tokens. – Test `franko-app/tests/layout.rs` (Lage und Maße der vier Bereiche per Widget-ID, Pixelfarben aus den Tokens, wgpu und tiny-skia); Fenster unter Wayland gestartet.
- [x] Systemumschaltung hell/dunkel wird beim Start übernommen; ein Schalter in den (vorläufigen) Einstellungen überschreibt sie. – `iced::system::theme()` beim Start, `theme_changes()` danach; Test `tests/color_scheme.rs` (Übernahme, Überschreiben, Speichern, Neustart, Klick im Einstellungsfenster).
- [x] Theme-Werte stammen nachweislich aus `tokens.json` (Test: Token ändern → Farbe im Theme ändert sich). – `theme::tests::changing_a_token_changes_the_theme`.
- [x] CI grün auf allen drei Plattformen (fmt, clippy `-D warnings`, test). – Run 49607812290 auf `46255a3`: ubuntu-latest, windows-latest, macos-latest, licenses und integration grün. Auf dem Weg dorthin behoben: Lizenzliste (`target/` fehlte im frischen Checkout); Server-Testzertifikate auf 800 Tage (macOS lehnt TLS-Serverzertifikate über 825 Tage ab); abgelaufene Zertifikate unter macOS (der Prüfer meldet sie nur als OSStatus -67818, Franko erklärt den Fehler jetzt über die Gültigkeitsdaten); zwei Tests unter Windows (offene Datenbank beim Löschen, langsamer Aufbau der Push-Verbindung über `localhost`); `.gitattributes` (LF überall). Testfehlschläge erscheinen als Annotationen am Lauf, weil die Logs nur angemeldet lesbar sind.
- [x] `cargo deny check` grün; `cargo about generate` erzeugt eine Liste ohne unbekannte Lizenzen. – Nach ADR 0004 (`etcetera` statt `directories`, CC0-Einzelausnahme für `hexf-parse`); `cargo xtask licenses`.
- [x] Anwenderhilfe ist unter der Pages-URL erreichbar. – https://rellit.github.io/franko/ antwortet mit 200 (Workflow „Pages“, Run 49593964907, `ec5c43f`, erfolgreich).
- [x] Kaltstart bis sichtbares Fenster < 500 ms im Release-Build auf einem aktuellen Rechner (gemessen und notiert). – 136–156 ms vom `exec` bis zum ersten Bild (5 Läufe, AMD Ryzen 7 5800X, Arch Linux, Wayland, `FRANKO_STARTUP_PROBE=1`), davon ~135 ms ab `main`.

## Tests

Unit-Tests für Token-Laden und Pfade; ein Iced-Headless-Test, der das Grundlayout rendert und die drei Bereiche findet.

## Anwenderhilfe

Startseite: Hinweis „in Entwicklung“ bleibt. Keine weiteren Änderungen.

## Offene Punkte

- GitHub-Repo `rellit/franko` mit Pages (GitHub Actions) eingerichtet (2026-12-15). Offen ist nur noch ein grüner CI-Lauf auf Windows und macOS.
- **ADR 0004:** CC0-1.0 als Einzelausnahme für `hexf-parse` (über Iced → wgpu → naga) ist bestätigt (Tim, 23.12.2026); `directories` wurde wegen MPL-2.0 (`option-ext`) durch `etcetera` ersetzt.
- Iceds `radio` gibt seine Beschriftung nicht an Widget-Operationen weiter (für Tests und Barrierefreiheit unsichtbar); die Einstellungen nutzen deshalb eigene Optionszeilen.
- Die Knöpfe der Aktionsleiste sind Platzhalter ohne Funktion (M08/M10); „Konto hinzufügen“ folgt in M02.
