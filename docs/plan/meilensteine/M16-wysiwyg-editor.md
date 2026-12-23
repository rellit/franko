# M16 – WYSIWYG-Editor

**Ziel:** Im Modus *Formatiert* schreibt man direkt in der formatierten Ansicht – mit Bildern, deren Größe man am Bild einstellt. Franko versendet daraus sauberes HTML mit eingebetteten Bildern und eine Textfassung.

**Voraussetzungen:** M10, M11, ADR 0021 (angenommen) · **Konzept:** Verfassen („Editor, zwei Modi“), Risiken · **Backlog:** F4

> Der Umfang folgt ADR 0021; Tim hat die Vorschläge am 21.12.2026 bestätigt.

## Umfang

- **Dokumentmodell** in `franko-core::richtext` (ohne I/O, testgetrieben): Blöcke (Absatz, Überschrift, Aufzählung, Nummerierung mit zwei Ebenen, Zitat, Bild, Signatur, unveränderbares Original-Zitat), Inline-Läufe (fett, kursiv, unterstrichen, durchgestrichen, Link), Positionen und Auswahl, Operationen (Einfügen, Löschen, Formatieren, Teilen/Verbinden, Blockart, Bild einfügen/Größe), Rückgängig/Wiederholen als Operationen mit wortweiser Zusammenfassung.
- **Ein- und Ausgabe** in `franko-mime`: Modell → HTML (kleine Teilmenge, Inline-Styles) + Textfassung; `multipart/alternative` mit `multipart/related` (Bilder mit `Content-ID`); eigenes HTML → Modell verlustfrei (Entwürfe); fremdes HTML (Einfügen) → Modell bereinigt; Markdown-Entwürfe → Modell.
- **Editor-Widget** in `franko-app`: Darstellung je Block mit Cache, Cursor und Auswahl (Maus, Tastatur, Doppel-/Dreifachklick), Pfeile/Pos1/Ende/Bild auf/Bild ab, Strg+Pfeile, Umschalt-Auswahl, Strg+A; IME mit Kandidatenfenster an der Cursorposition; Kontextmenü (Rechtschreibung, Ausschneiden/Kopieren/Einfügen, Link bearbeiten); Bildlauf und Cursor sichtbar halten; Iced-Interna in einem Modul.
- **Formatleiste** wie heute plus **Bild**: fett, kursiv, unterstrichen, Link, Überschrift, Aufzählung, Nummerierung, Zitat, Bild; Kürzel Strg+B/I/U/K; Markdown-Schnellformat beim Tippen.
- **Bilder:** einfügen per Knopf, Drag & Drop, Zwischenablage; Größe per Griff (Seitenverhältnis fest) und Menü **Klein · Mittel · Groß · Original**; beim Senden herunterrechnen (gewählte Breite × 2, höchstens 1600 px), EXIF-Drehung, Metadaten entfernen; PNG, JPEG, GIF, WebP.
- **Zwischenablage** mit Text, HTML und Bildern (`arboard`, ADR 0021 Punkt 4).
- **Rechtschreibung** mit Wellenlinien und dem vorhandenen Kontextmenü (Vorschläge, Ignorieren, Zum Wörterbuch hinzufügen).
- **Antworten/Weiterleiten** von HTML-Mails mit dem Original als unveränderbarem Zitatblock (Blitz-Darstellung); Text-Mails als bearbeitbare Zitate.
- **Signaturen** im selben Editor (Einstellungen → Signaturen), auch mit Bild.
- **Leistung:** nur geänderte Blöcke neu auslegen; bei langen Mails zuerst den sichtbaren Ausschnitt.
- Signieren/Verschlüsseln (PGP/MIME, S/MIME) mit der neuen MIME-Struktur.

## Abnahmekriterien

- [x] Modell: Einfügen, Löschen über Blockgrenzen, Formatieren einer Auswahl, Enter/Backspace in Listen und Zitaten, Rückgängig/Wiederholen ergeben die erwarteten Blöcke und Läufe (Unit, `franko-core`).
- [x] HTML-Ausgabe → Einlesen → HTML-Ausgabe ist für alle Blockarten und Formatierungen gleich (Unit, `franko-mime`).
- [x] Eine Mail mit zwei Bildern geht als `multipart/alternative` (Text, `multipart/related` mit HTML und zwei Bildteilen mit `Content-ID`) hinaus; die Bilder sind auf die gewählte Breite × 2 verkleinert, gedreht nach EXIF und ohne GPS-Daten (Unit + Integrationstest gegen den Test-SMTP).
- [x] Klick, Pfeile (auch über weiche Umbrüche und Blöcke), Pos1/Ende, Umschalt-Auswahl und Strg+B wirken wie im Spike (UI-Test, `iced_test`).
- [x] Bild per Knopf einfügen, am Griff vergrößern, über das Menü auf **Klein** setzen; Rückgängig stellt die vorherige Größe wieder her (UI-Test).
- [x] Rechtschreibfehler im Modus *Formatiert* tragen eine Wellenlinie, Rechtsklick zeigt Vorschläge (UI-Test mit Schnappschuss).
- [x] Antwort auf eine HTML-Mail mit Tabelle: Die Tabelle steht unverändert im Zitat der gesendeten Mail (Integrationstest).
- [x] Ein Markdown-Entwurf aus 0.9 öffnet sich formatiert und geht unverändert hinaus (Unit).
- [x] Einfügen von HTML aus der Zwischenablage übernimmt fett, kursiv, Links und Listen und verwirft Skripte, Styles und fremde Schriften (Unit).
- [x] Tippen in einer Mail mit 2000 Absätzen bleibt unter 5 ms je Tastendruck (Messung im Test).
- [x] Signatur mit Bild aus den Einstellungen erscheint im Verfassen-Fenster und in der gesendeten Mail (UI- und Unit-Test).
- [x] IME (Deutsch mit toten Tasten, Japanisch) und Kandidatenfenster an der Cursorposition auf Windows, macOS und Linux (manuelle Prüfung, dokumentiert). – von Tim im Alltag bestätigt (23.12.2026), ohne eigenes Protokoll je System.
- [x] `tests/english.rs` zeichnet das Verfassen-Fenster mit dem neuen Editor und das Bildmenü.

## Tests

Unit (Modell, Ein-/Ausgabe, Bilder verkleinern), Headless-UI mit `iced_test` (wie `spikes/wysiwyg`), Integration gegen die Docker-Testumgebung (Versand, Antworten), manuelle IME-Prüfung je Plattform.

## Anwenderhilfe

`schreiben/verfassen.md` (Formatiert, Bilder, Schnellformat), `schreiben/identitaeten-und-signaturen.md` (Signaturen mit Bild), `referenz/tastenkuerzel.md`, `HILFE-ANNAHMEN.md`; Screenshots des Verfassen-Fensters.

## Offene Punkte

- **IME (manuelle Prüfung) – von Tim bestätigt (23.12.2026).** Geprüft werden sollte: Deutsch mit toten Tasten und Japanisch mit Kandidatenfenster auf Windows, macOS und Linux. Das Widget meldet die Cursorposition an Iced (`InputMethod::Enabled`), die Komposition steht vorläufig im Text; automatisch geprüft ist nur der Ablauf mit simulierten Ereignissen (`input_method_composes_in_place_and_commits_once`: Komposition ersetzt die Auswahl, Commit einmal, tote Taste, Rückgängig), nicht das Kandidatenfenster der Systeme. Ergebnis hier eintragen, dann das Kriterium abhaken.
- Screenreader: Iced 0.14 hat keine Anbindung (gilt für die ganze App).
- Nachweise zu den Kriterien: Modell `franko-core/src/richtext/tests.rs`; HTML-Rundlauf `franko-mime/src/rich/tests.rs` (`html_round_trip_is_stable`); Bilder verkleinern, EXIF, GPS `franko-mime/src/pictures/tests.rs`; Versand, Antwort mit Tabelle, Bild per Knopf/Griff/Menü, Wellenlinie, Einfügen, Signatur mit Bild in `franko-app/tests/rich.rs` (gegen Mock-IMAP/-SMTP im Prozess, nicht gegen die Docker-Umgebung); Tastatur und Maus `franko-app/src/ui/rich_editor/tests.rs`; Markdown-Entwurf und Signaturblöcke `franko-app/src/compose/tests.rs`.
- Leistung: 2000 Absätze lokal etwa 2 ms je Tastendruck (Release), im Testprofil höchstens 15 ms erlaubt (langsame CI).
- Inter liegt nur aufrecht als variable Schrift bei; für Kursiv sind die statischen Schnitte Inter Italic und Inter SemiBold Italic eingebunden (OFL-1.1). Fett-kursiv zeigt der Editor als SemiBold Italic.
- Wechsel *Formatiert* → *Nur Text*: Bilder werden Anhänge, Formatierung fällt weg; gleich wieder zurück ohne Änderung stellt das Dokument her. Von *Nur Text* nach *Formatiert* kommt eine formatierte Signatur nur als Text zurück (ohne Bilder).
- Eingefügtes HTML: Bilder aus dem Internet und `data:`-Bilder fallen weg (Bilder-Regel); ein Bild allein in der Zwischenablage wird eingefügt.
- Entwürfe, die vor M16 als JSON ohne Dokument gespeichert wurden, öffnen aus ihrem Text; eingebettete Bilder solcher Entwürfe werden Anhänge.
- Bilder entfernter Signaturen bleiben bis zum nächsten Start im Ordner `signatures` (Rückgängig); beim Start räumt Franko Dateien weg, auf die keine Signatur mehr verweist.
- **Anhängen** hängt jetzt immer an (auch Bilder); nur ins Fenster gezogene Bilder kommen im Modus *Formatiert* in den Text (ergänzt beim Schreiben der Hilfe, steht in `HILFE-ANNAHMEN.md`).
