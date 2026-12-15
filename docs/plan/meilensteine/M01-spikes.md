# M01 – Spikes

**Ziel:** Die technischen Risiken aus dem Konzept sind geklärt und als ADRs entschieden, bevor Funktionen darauf gebaut werden.

**Voraussetzungen:** M00 · **Konzept:** Risiken, Technische Architektur · **Zeitrahmen:** pro Spike begrenzt, Code ist Wegwerf-Code in `spikes/` (nicht im Workspace-Default)

## Umfang

| Spike | Frage | Ergebnis |
| --- | --- | --- |
| HTML-Engine | litehtml oder Blitz (über `iced_webview_v2`)? Darstellung von ca. 200 echten Mails (Newsletter, Rechnungen, Firmen-Mails), Tempo, Speicher, Build auf allen drei Plattformen, Lizenzfolgen | ADR 0002 |
| IMAP-Bibliothek | `imap-next` oder `async-imap`: IDLE, AUTHENTICATE (SASL), CONDSTORE/QRESYNC, NOTIFY, Literal-Handling, Fehlertoleranz | ADR 0003 |
| Virtualisierte Liste | 100.000 Zeilen flüssig scrollen in Iced (eigenes Widget vs. vorhandene) | ADR + Prototyp-Widget |
| Drag & Drop | `iced_drop` oder eigenes Widget; Ziehen von Listenzeilen auf Baum-Einträge mit Drop-Hervorhebung; Datei-Drop von außen (winit) | ADR |
| Mehrfenster | Zweites Fenster (Mail, Verfassen) über `iced::daemon` mit geteiltem Zustand | Notiz |
| Editor | Iced-`text_editor`: Wellenlinien oder Hervorhebung für Rechtschreibfehler, Kontextmenü, Markdown-Hervorhebung | ADR |
| Rechtschreib-APIs | Windows `ISpellChecker`, macOS `NSSpellChecker`, Linux Hunspell-Wörterbücher (`spellbook` vs. `libhunspell` zur Laufzeit) | ADR, Lizenzfrage MPL beantworten lassen |
| Krypto | rPGP und `cms`/`smime-tree`: Mails aus GnuPG, Thunderbird und Outlook prüfen/entschlüsseln; Signieren und Verschlüsseln, das diese Clients lesen | ADR |
| Barrierefreiheit | Stand der Screenreader-Unterstützung in Iced 0.14 | Notiz |

## Abnahmekriterien

- [x] Für jeden Spike gibt es ein ADR (oder eine Notiz) mit Optionen, Messwerten und Entscheidung bzw. Entscheidungsvorlage. – ADR 0002, 0003, 0005–0009; Notizen Mehrfenster und Barrierefreiheit in [`docs/plan/SPIKES.md`](../SPIKES.md).
- [x] Offene Lizenzfragen (MPL-2.0) sind dem Maintainer zur Entscheidung vorgelegt; `deny.toml` spiegelt die Entscheidung. – Vorlagen in ADR 0002 (Blitz/Stylo, 14 Crates) und ADR 0008 (`spellbook`), zusätzlich `bzip2-1.0.6` in ADR 0009; solange nicht entschieden ist, bleibt MPL-2.0 in `deny.toml` gesperrt und keine betroffene Crate im Workspace.
- [x] Konzept und betroffene Meilenstein-Dateien sind an die Ergebnisse angepasst. – Konzept (Bausteine, Rechtschreibung, Risiken, offene Fragen), CLAUDE.md (Technik, offene Entscheidungen), M02, M04, M05, M08, M10, M11, M12, M14.

## Tests

Spike-Code braucht keine Tests; Messwerte (Renderzeit, Speicher, FPS) werden im ADR dokumentiert.

## Anwenderhilfe

Keine Änderungen.

## Offene Punkte

- **Für Tim – HTML-Engine:** Test mit ca. 200 eigenen Mails nach der Anleitung in ADR 0002 und Entscheidung litehtml oder Blitz.
- **Für Tim – Lizenzen:** MPL-2.0 für Stylo-Familie (Blitz) und `spellbook`? Lizenz `bzip2-1.0.6` für `libbz2-rs-sys` oder rPGP ohne bzip2?
- Der HTML-Spike nutzt ein synthetisches Korpus (sechs Mails) statt echter Postfächer; Build auf Windows und macOS ist nicht geprüft (nur Linux verfügbar), ebenso die Rechtschreib-APIs von Windows und macOS.
- Messwerte für die Liste stammen von einem Rechner (Linux, Ryzen 7 5800X, RX 580).
