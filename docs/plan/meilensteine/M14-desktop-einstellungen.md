# M14 – Desktop-Integration & Einstellungen

**Ziel:** Franko fühlt sich auf jeder Plattform zu Hause an: Layout-Varianten, Benachrichtigungen, Tray, vollständige Einstellungen, About mit Lizenzen und Hilfe-Menü.

**Voraussetzungen:** M08, M11 · **Konzept:** Designvorschlag, Aktionen und Bedienung, Lizenzen und About-Dialog

## Umfang

- Layout laut Konzept: Ordnerleiste links/rechts/ausgeblendet; Liste und Vorschau nebeneinander/untereinander/nur Liste; Listenzeilen zweizeilig oder einzeilig mit Spalten (Spalten ein-/ausblendbar, verschiebbar); Dichte komfortabel/kompakt; Breiten und Höhen ziehbar und gespeichert; Titelleiste des Systems.
- Theme: System/Hell/Dunkel; Kontofarben wählbar (Palette aus den Tokens).
- Benachrichtigungen (`notify-rust`) für neue Mails im Posteingang (Absender, Betreff), pro Konto abschaltbar; Klick öffnet die Mail.
- Tray-/Dock-Symbol (`tray-icon`) mit Ungelesen-Zahl des gemeinsamen Posteingangs; Schließen minimiert optional in den Tray.
- Einstellungsfenster vollständig, Seiten wie in `site/src/content/docs/referenz/einstellungen.md`: Allgemein, Darstellung, Konten, Sonderordner, Aktionsleiste, Lesen, Schreiben, Signaturen, Schlüssel & Zertifikate, Tastenkürzel, Erweitert (Cache, Protokoll, Speicherorte).
- About-Dialog nach `docs/design/screens/franko-about.png`: Name, Version, Commit, Build-Datum, Plattform, Grafik-Backend; „Diagnose kopieren“; MIT mit Copyright-Zeile; durchsuchbare Drittanbieterliste aus `cargo about` (eingebettet) mit Zusammenfassung je Lizenz und vollem Lizenztext; Zusatzliste für Inter (OFL-1.1) und Lucide (ISC); Links zu Website, Quellcode, Fehler melden.
- Hilfe-Menü und F1: öffnen die passende Seite der Anwenderhilfe im Browser (kontextbezogen, Zuordnung in einer Tabelle).
- Barrierefreiheit: vollständige Tastaturbedienung, sichtbarer Fokus, Kontraste laut Tokens; Screenreader soweit Iced es hergibt (Stand M01: Iced 0.14 ohne AccessKit, siehe `docs/plan/SPIKES.md`).

## Abnahmekriterien

- [x] Alle Layout-Kombinationen (Ordnerleiste × Liste/Vorschau) rendern korrekt (Snapshot-Tests) und bleiben nach Neustart erhalten. (`tests/layout.rs`: `every_layout_combination_places_its_areas`, `layout_survives_a_restart`, `right_folders_and_stacked_list_resize`, `column_headers_sort_move_and_toggle`)
- [ ] Benachrichtigung erscheint für neue Mail im Posteingang eines Kontos mit eingeschalteter Benachrichtigung und sonst nicht (manuelle Prüfung je Plattform, Logik als Unit-Test).
- [ ] „Diagnose kopieren“ legt Version, Commit, Plattform und Grafik-Backend in die Zwischenablage.
- [ ] About-Dialog listet jede Laufzeit-Abhängigkeit mit Lizenz; Abgleich gegen `cargo about` im Test.
- [ ] Jede Einstellung hat eine Hilfe-Seite oder einen Abschnitt; F1 im Einstellungsfenster öffnet die passende Seite (Test der Zuordnungstabelle: jede Seite existiert im `site`-Build).
- [ ] Alle Funktionen der Hauptansicht sind ohne Maus erreichbar (manuelle Checkliste).

## Tests

Snapshot-Tests, Unit (Einstellungen-Schema, Migration), Link-Check Hilfe ↔ App.

## Anwenderhilfe

`referenz/einstellungen.md` vollständig, `erste-schritte/oberflaeche.md` (Layouts), `ueber/lizenzen.md`.

## Offene Punkte

- `mailto:`-Handler (Franko als Standard-Mailprogramm registrieren) steht nicht im Konzept. Vorschlag: in M14 aufnehmen, nur auf Nutzerwunsch registrieren – Entscheidung des Maintainers.
