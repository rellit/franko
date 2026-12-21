# M16 – WYSIWYG-Editor

**Ziel:** Im Modus *Formatiert* schreibt man direkt in der formatierten Ansicht – mit Bildern, deren Größe man am Bild einstellt. Franko versendet daraus sauberes HTML mit eingebetteten Bildern und eine Textfassung.

**Voraussetzungen:** M10, M11, ADR 0021 (angenommen) · **Konzept:** Verfassen („Editor, zwei Modi“), Risiken · **Backlog:** F4

> Die Punkte unter „Umfang“ folgen den Vorschlägen aus ADR 0021. Was Tim dort ändert, wird hier nachgezogen, bevor die Umsetzung beginnt.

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

- [ ] Modell: Einfügen, Löschen über Blockgrenzen, Formatieren einer Auswahl, Enter/Backspace in Listen und Zitaten, Rückgängig/Wiederholen ergeben die erwarteten Blöcke und Läufe (Unit, `franko-core`).
- [ ] HTML-Ausgabe → Einlesen → HTML-Ausgabe ist für alle Blockarten und Formatierungen gleich (Unit, `franko-mime`).
- [ ] Eine Mail mit zwei Bildern geht als `multipart/alternative` (Text, `multipart/related` mit HTML und zwei Bildteilen mit `Content-ID`) hinaus; die Bilder sind auf die gewählte Breite × 2 verkleinert, gedreht nach EXIF und ohne GPS-Daten (Unit + Integrationstest gegen den Test-SMTP).
- [ ] Klick, Pfeile (auch über weiche Umbrüche und Blöcke), Pos1/Ende, Umschalt-Auswahl und Strg+B wirken wie im Spike (UI-Test, `iced_test`).
- [ ] Bild per Knopf einfügen, am Griff vergrößern, über das Menü auf **Klein** setzen; Rückgängig stellt die vorherige Größe wieder her (UI-Test).
- [ ] Rechtschreibfehler im Modus *Formatiert* tragen eine Wellenlinie, Rechtsklick zeigt Vorschläge (UI-Test mit Schnappschuss).
- [ ] Antwort auf eine HTML-Mail mit Tabelle: Die Tabelle steht unverändert im Zitat der gesendeten Mail (Integrationstest).
- [ ] Ein Markdown-Entwurf aus 0.9 öffnet sich formatiert und geht unverändert hinaus (Unit).
- [ ] Einfügen von HTML aus der Zwischenablage übernimmt fett, kursiv, Links und Listen und verwirft Skripte, Styles und fremde Schriften (Unit).
- [ ] Tippen in einer Mail mit 2000 Absätzen bleibt unter 5 ms je Tastendruck (Messung im Test).
- [ ] Signatur mit Bild aus den Einstellungen erscheint im Verfassen-Fenster und in der gesendeten Mail (UI- und Unit-Test).
- [ ] IME (Deutsch mit toten Tasten, Japanisch) und Kandidatenfenster an der Cursorposition auf Windows, macOS und Linux (manuelle Prüfung, dokumentiert).
- [ ] `tests/english.rs` zeichnet das Verfassen-Fenster mit dem neuen Editor und das Bildmenü.

## Tests

Unit (Modell, Ein-/Ausgabe, Bilder verkleinern), Headless-UI mit `iced_test` (wie `spikes/wysiwyg`), Integration gegen die Docker-Testumgebung (Versand, Antworten), manuelle IME-Prüfung je Plattform.

## Anwenderhilfe

`schreiben/verfassen.md` (Formatiert, Bilder, Schnellformat), `schreiben/identitaeten-und-signaturen.md` (Signaturen mit Bild), `referenz/tastenkuerzel.md`, `HILFE-ANNAHMEN.md`; Screenshots des Verfassen-Fensters.

## Offene Punkte

- Umfangsfragen aus ADR 0021 (Formatierung, Antworten auf HTML-Mails, `arboard`, Signaturbilder) – Antwort von Tim steht aus.
- Screenreader: Iced 0.14 hat keine Anbindung (gilt für die ganze App).
