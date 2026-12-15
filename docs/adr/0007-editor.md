# 0007 – Editor: Hervorhebung, Rechtschreib-Markierung, Kontextmenü

- **Status:** angenommen
- **Datum:** 2026-12-15
- **Meilenstein:** M01

## Kontext

Das Verfassen-Fenster nutzt den Iced-`text_editor` in zwei Modi (*Nur Text*, *Formatiert* mit
Markdown). Offen war: Kann der Editor Rechtschreibfehler mit Wellenlinien markieren? Lässt sich ein
eigenes Kontextmenü mit Vorschlägen bauen? Wie wird Markdown hervorgehoben?

Spike: `spikes/editor` (`ICED_TEST_BACKEND=tiny-skia cargo run -p spike-editor`), headless mit
`iced_test` und Schnappschuss.

## Ergebnisse

| Prüfung | Ergebnis |
| --- | --- |
| Eigener `Highlighter` (`highlight_with`) färbt Überschriften, **fett**, Links und Fehlerwörter | ok |
| Wellen- oder normale Unterstreichung im Editor | **nicht möglich**: `highlighter::Format` kennt in Iced 0.14 nur Farbe und Schrift; Unterstreichen gibt es nur in `rich_text` (nur lesend) |
| Rechtsklick: `mouse_area` um den Editor liefert Position und Klick | ok |
| Wort unter dem Zeiger: `Action::Click(position)` + `Action::SelectWord`, dann `Content::selection()` | ok |
| Menü mit Vorschlägen als `stack` + `pin` an der Zeigerposition; Vorschlag ersetzt das Wort (`Edit::Paste`) | ok |

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| **A: Fehlerwörter farbig (Token `spellError`) über den Highlighter** | Bordmittel, funktioniert mit IME und Umbrüchen, keine Glyph-Positionen nötig | keine gewohnte Wellenlinie | – |
| B: Wellenlinien als Overlay | gewohnte Darstellung | Glyph-Positionen des Editors sind nicht zugänglich; eigene Textmessung müsste exakt mitlaufen (Umbruch, Scrollen, IME) – fehleranfällig | – |
| C: eigener Editor | alles möglich | sehr großer Aufwand (Cursor, Auswahl, IME, Undo) | – |
| D: Patch an Iced (`Format` um Unterstreichung erweitern) | richtige Lösung | Fork oder Upstream-Beitrag, Pflege bis zum Release | MIT |

## Entscheidung

Rechtschreibfehler werden **farbig hervorgehoben (A)**, wie im Konzept als Fallback vorgesehen.
Markdown-Hervorhebung und Fehlermarkierung laufen in einem gemeinsamen eigenen `Highlighter`; das
Kontextmenü ist eigener Code (Rechtsklick → Wort bestimmen → Menü mit Vorschlägen, *Ignorieren*,
*Zum Wörterbuch hinzufügen*). Ein Upstream-Beitrag für Unterstreichungen (D) wird nach V1 erwogen.

## Folgen

- Fehlerstellen kommen asynchron von der Rechtschreibprüfung (ADR 0008) und gehen als `Settings` an
  den Highlighter; ändert sich die Liste, färbt der Editor neu.
- Überlappende Bereiche (Fehlerwort in fettem Text) werden im Highlighter aufgelöst: Fehlerfarbe
  gewinnt, Schrift bleibt.
- Die Anwenderhilfe beschreibt die farbige Markierung, nicht Wellenlinien.
