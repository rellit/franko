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

- [ ] Für jeden Spike gibt es ein ADR (oder eine Notiz) mit Optionen, Messwerten und Entscheidung bzw. Entscheidungsvorlage.
- [ ] Offene Lizenzfragen (MPL-2.0) sind dem Maintainer zur Entscheidung vorgelegt; `deny.toml` spiegelt die Entscheidung.
- [ ] Konzept und betroffene Meilenstein-Dateien sind an die Ergebnisse angepasst.

## Tests

Spike-Code braucht keine Tests; Messwerte (Renderzeit, Speicher, FPS) werden im ADR dokumentiert.

## Anwenderhilfe

Keine Änderungen.

## Offene Punkte
