# M00 – Fundament

**Ziel:** Ein leeres Franko-Fenster mit dem Drei-Bereiche-Layout und dem Petrol-Theme startet auf Windows, Linux und macOS; CI, Lizenzcheck und Pages laufen.

**Voraussetzungen:** keine · **Konzept:** Technische Architektur, Lizenzen und About-Dialog, Designvorschlag

## Umfang

- Cargo-Workspace nach `CLAUDE.md` (Crates zunächst mit leeren Modulen), `rust-version`, Edition 2024.
- `franko-app`: Iced-0.14-Anwendung über `iced::daemon` (Mehrfenster vorbereitet), statisches Drei-Bereiche-Layout mit Platzhaltern (Ordnerleiste, Aktionsleiste, Liste, Vorschau) nach `docs/design/screens/franko-hauptfenster-hell.png`.
- Theme-Modul aus `docs/design/tokens.json` (hell/dunkel, folgt dem System), Inter mitliefern, Lucide-Icons als SVG.
- Plattformpfade über `directories` (Einstellungen, Cache, Daten) so wählen, dass sie zur Tabelle in `site/src/content/docs/erste-schritte/installation.md` passen, oder die Seite anpassen; Einstellungsdatei TOML mit Versionsfeld.
- Logging mit `tracing`, Log-Datei im Datenverzeichnis, ohne Inhalte.
- CI (`.github/workflows/ci.yml`) aktiv; `deny.toml` und `about.toml` gegen echte Abhängigkeiten validieren; `cargo about` erzeugt `target/licenses.html`.
- Pages-Workflow einmal erfolgreich durchlaufen lassen (Repo-Einstellung „Pages: GitHub Actions“).

## Nicht im Umfang

Netzwerk, Konten, echte Daten.

## Abnahmekriterien

- [ ] `cargo run -p franko-app` öffnet ein Fenster mit Ordnerleiste links, Aktionsleiste, Liste und Vorschau in den Farben der Tokens.
- [ ] Systemumschaltung hell/dunkel wird beim Start übernommen; ein Schalter in den (vorläufigen) Einstellungen überschreibt sie.
- [ ] Theme-Werte stammen nachweislich aus `tokens.json` (Test: Token ändern → Farbe im Theme ändert sich).
- [ ] CI grün auf allen drei Plattformen (fmt, clippy `-D warnings`, test).
- [ ] `cargo deny check` grün; `cargo about generate` erzeugt eine Liste ohne unbekannte Lizenzen.
- [ ] Anwenderhilfe ist unter der Pages-URL erreichbar.
- [ ] Kaltstart bis sichtbares Fenster < 500 ms im Release-Build auf einem aktuellen Rechner (gemessen und notiert).

## Tests

Unit-Tests für Token-Laden und Pfade; ein Iced-Headless-Test, der das Grundlayout rendert und die drei Bereiche findet.

## Anwenderhilfe

Startseite: Hinweis „in Entwicklung“ bleibt. Keine weiteren Änderungen.

## Offene Punkte
