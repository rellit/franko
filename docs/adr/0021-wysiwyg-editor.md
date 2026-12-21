# 0021 – WYSIWYG-Editor zum Verfassen

- **Status:** vorgeschlagen (Richtung entschieden: Tim, 17.12.2026, Backlog F4 – „echtes WYSIWYG, auf jeden Fall vor V1“; Umsetzung und Umfangsfragen unten zur Bestätigung)
- **Datum:** 2026-12-21
- **Meilenstein:** M16

## Kontext

Das Verfassen-Fenster kennt *Nur Text* und *Formatiert*. *Formatiert* ist heute Markdown im Iced-`text_editor`
mit kleiner Leiste; Bilder gehen nur als Anhang. Konzept und ADR 0007 hatten einen eigenen Rich-Text-Editor für
V1 ausgeschlossen („sehr großer Aufwand“). Tim hat in F4 entschieden: echtes WYSIWYG mit Bildern und
Bildgröße, vor 1.0 („So ist das ja nur was für Nerds.“).

Randbedingungen: Iced 0.14 hat keinen Rich-Text-Editor (nur das lesende `rich_text`), kein JavaScript und keine
Web-Engine (Konzept), Lizenz-Policy, alle drei Plattformen gleichwertig, Rechtschreibprüfung (ADR 0008), IME
für Eingabemethoden, Rückgängig, die UI liest nur aus dem Cache.

Spike: `spikes/wysiwyg` (`ICED_TEST_BACKEND=tiny-skia SNAP_DIR=… cargo run --release -p spike-wysiwyg`),
headless mit `iced_test`. Ein Dokumentmodell ohne I/O (Blöcke mit Inline-Läufen) und ein Widget, das je Block
einen Iced-`Paragraph` mit Spans auslegt und Cursor, Treffer und Bewegung aus den cosmic-text-Läufen bestimmt
(`iced::advanced::graphics::text::Paragraph::buffer()`).

## Ergebnisse des Spikes

| Prüfung | Ergebnis |
| --- | --- |
| Darstellung: Überschrift, fett, kursiv, Link, Unterstreichung, Aufzählung, Nummerierung, Zitat, Bild | ok; Unter- und Durchstreichen zeichnet das Widget selbst aus den Glyphen (`metadata` = Span) |
| Rechtschreibfehler als **Wellenlinie** | ok (aus 2-px-Flächen unter den Glyphen) – im eigenen Widget geht, was ADR 0007 im `text_editor` nicht konnte |
| Klick setzt den Cursor (`Buffer::hit`), auch in umbrochenen Zeilen | ok, 8/8 Positionen exakt |
| Tippen übernimmt den Stil links vom Cursor | ok |
| Strg+Umschalt+Rechts wählt ein Wort, Strg+B formatiert und hebt auf | ok |
| Pfeil hoch/runter über weiche Umbrüche und Blockgrenzen, gleiche x-Lage | ok, Abweichung ≤ 8 px (Glyphgrenze); Bilder werden übersprungen |
| Pos1/Ende auf der sichtbaren Zeile | ok |
| Enter in Listen (neuer Punkt, leerer Punkt beendet die Liste), Backspace verbindet | ok |
| Auswahl mit der Maus über mehrere Blöcke, Hervorhebung je Zeile (`LayoutRun::highlight`), Löschen | ok |
| IME: Vorschau und Übernahme; Position fürs Kandidatenfenster per `Shell::request_input_method` | Ereignisse ok; die Lage des Kandidatenfensters ist nur am echten Fenster prüfbar |
| Bild: Klick wählt es (Rahmen, Griff), Ziehen am Griff ändert die Breite, Seitenverhältnis bleibt | ok (240×150 → 320×200) |
| Rückgängig/Wiederholen, ein Ziehen = ein Schritt | ok (Schnappschüsse) |
| Kopieren | Text ok; die Iced-Zwischenablage (`window_clipboard` 0.5) kann **nur Text** |
| HTML- und Textausgabe aus dem Modell | ok (`<p>`, `<h2>`, `<ul>/<ol>`, `<blockquote>`, `<img src="cid:…" width>`) |
| Leistung, 2000 Absätze (≈ 300 kB) | erstes Auslegen 265 ms; nach einem Tastendruck 0,5 ms (nur der geänderte Block); Breite ändern 245 ms |

Stolperstein: Iced zeichnet je Ebene erst Flächen, dann Bilder, dann Text. Was über einem Bild liegen soll
(Auswahlrahmen, Griff), braucht eine eigene Ebene (`Renderer::with_layer`).

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| **A: Eigenes Widget auf Iced-`Paragraph`/cosmic-text** (Spike) | Gleiche Textdarstellung wie der Rest der App; Blöcke, Bilder, Wellenlinien, eigenes Kontextmenü; Modell testbar in `franko-core`; keine neue Abhängigkeit | Großer Aufwand (Auswahlmodell, IME, Bidi, Rückgängig, Zwischenablage); hängt an `Paragraph::buffer()` und der cosmic-text-API – Iced-Upgrades brauchen Pflege | MIT/Apache-2.0 (schon im Baum) |
| B: `parley::PlainEditor` (über Blitz im Baum) | Fertige Cursor-, Auswahl- und IME-Logik | Nur ein Stil für den ganzen Text (kein Rich Text), eigene Textauslegung neben Iced – Glyphen müssten selbst gezeichnet oder wie bei Blitz gerastert werden | Apache-2.0/MIT |
| C: cosmic-text `Editor` direkt | Fertige Bewegung und Auswahl | Attribute nur je Zeile, kein Blockmodell (Listen, Zitat, Bild); Iceds `text_editor` nimmt keine Attribute | MIT/Apache-2.0 |
| D: Vorhandene Iced-Crates (z. B. `iced_plus_components`) | Schneller Start | Markdown-artig statt WYSIWYG, Version 0.1, kein Bildblock | prüfen |
| E: Web-Engine | WYSIWYG wie im Browser | Widerspricht „kein JavaScript“; Blitz kann nicht bearbeiten | – |
| F: Beitrag zu Iced (Rich-Text-Editor upstream) | Richtige Lösung für alle | Zeitplan nicht in unserer Hand | MIT |

## Entscheidung (Vorschlag)

**Option A:** Franko bekommt einen eigenen Rich-Text-Editor. Das Dokumentmodell mit Operationen und Rückgängig
liegt ohne I/O in `franko-core` (`richtext`), Ein- und Ausgabe (HTML, Text, Markdown-Entwürfe) in `franko-mime`,
das Widget in `franko-app`. Was das Widget von Iced-Interna braucht (`Paragraph::buffer()`, Läufe, Treffer), liegt
in einem Modul, damit ein Iced-Upgrade eine Stelle trifft. Ein Upstream-Beitrag (F) bleibt möglich, wenn das
Widget stabil ist.

### Umfang – Vorschläge, die Tim bestätigt oder ändert

1. **Formatierung:** fett, kursiv, unterstrichen, durchgestrichen, Link, Überschrift (eine Ebene), Aufzählung,
   Nummerierung (je eine Ebene, Einrücken mit Tab als zweite Ebene), Zitat, Bild. **Nicht** in V1: Schriftart,
   Schriftgröße, Farben, Tabellen – Mails bleiben in jedem Programm lesbar, und die Leiste bleibt klein.
2. **Antworten und Weiterleiten von HTML-Mails:** Das Original steht als **unveränderbarer Zitatblock** im Editor,
   dargestellt mit Blitz wie beim Lesen, und geht als bereinigtes Original-HTML in `<blockquote>` hinaus. So bleiben
   Tabellen und Layout fremder Mails erhalten (wie Thunderbird und Outlook). Text-Mails werden zu bearbeitbaren
   Zitatblöcken. Alternative: fremdes HTML ins Modell umwandeln (bearbeitbar, aber verlustbehaftet).
3. **Bilder:** einfügen per Knopf **Bild**, Drag & Drop und aus der Zwischenablage; Größe per Griff
   (Seitenverhältnis fest) und Menü **Klein · Mittel · Groß · Original** (25 · 50 · 100 % der Textbreite bzw.
   Originalbreite). Beim Senden auf die gewählte Breite × 2 (für hochauflösende Bildschirme), höchstens 1600 px,
   herunterrechnen (`image`, schon im Baum), EXIF-Drehung anwenden (`kamadak-exif`, BSD-2-Clause, schon über Iced im
   Baum), neu kodieren und damit Metadaten wie GPS entfernen. Versand als `multipart/related` mit `Content-ID`
   innerhalb von `multipart/alternative`. Die vorhandene Größenprüfung vor dem Senden zählt die Bilder mit.
4. **Zwischenablage:** Kopieren als Text und HTML, Einfügen von Text, HTML (bereinigt, ins Modell) und Bildern. Dafür
   reicht `window_clipboard` nicht; Vorschlag: **`arboard`** (MIT/Apache-2.0) nur in `franko-app`. Ohne `arboard`
   ginge in V1 nur Text.
5. **Markdown bleibt als Schnellformat:** `**fett**`, `*kursiv*`, `- ` und `1. ` am Zeilenanfang, `> `, `# ` werden
   beim Tippen umgewandelt. Vorhandene Markdown-Entwürfe werden beim Öffnen ins Modell übernommen.
6. **Nur Text** bleibt der Iced-`text_editor` (geringes Risiko); die Einstellung `editor` je Identität gilt weiter.
7. **Signaturen** bekommen denselben Editor; Bilder in Signaturen (Logo) sind damit möglich und kommen mit (bisher
   „nach V1“, M11).
8. **Rückgängig:** Operationen statt Schnappschüssen, Tippen wortweise zusammengefasst, begrenzte Tiefe.
9. **Barrierefreiheit:** Iced 0.14 hat keine Screenreader-Anbindung; das gilt für die ganze App. Der Editor bekommt
   vollständige Tastaturbedienung; Screenreader bleiben ein bekannter Mangel (Konzept „Risiken“).
10. **Rechts-nach-links-Schrift:** Darstellung kommt von cosmic-text; Cursorbewegung ist in V1 logisch, nicht visuell.

## Folgen

- Neuer Meilenstein **M16 „WYSIWYG-Editor“** vor M15; 1.0 verschiebt sich um diesen Meilenstein.
- Konzept: Funktionstabelle, „Editor, zwei Modi“, Risiko „Kein formatierter Rich-Text-Editor in Iced“ und die
  Entscheidungstabelle („Formatiert schreiben“) verweisen auf diese ADR.
- ADR 0007 gilt weiter für *Nur Text*; im Modus *Formatiert* markiert die Rechtschreibprüfung mit Wellenlinien.
- Leistung: Nur geänderte Blöcke werden neu ausgelegt. Bei sehr langen Mails dauert eine Breitenänderung spürbar
  (245 ms bei 2000 Absätzen); M16 legt dann zuerst den sichtbaren Ausschnitt aus und schätzt den Rest.
- Tests: Modell und Ein-/Ausgabe als Unit-Tests, Widget headless mit `iced_test` wie im Spike, `tests/english.rs`
  mit dem neuen Editor. IME und Kandidatenfenster brauchen eine manuelle Prüfung je Plattform.
- Anwenderhilfe: `schreiben/verfassen.md`, `schreiben/identitaeten-und-signaturen.md`, Tastenkürzel,
  `HILFE-ANNAHMEN.md`, Screenshots – im Meilenstein, wenn das Verhalten feststeht.
