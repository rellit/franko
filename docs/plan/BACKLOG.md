# Backlog: Bugs und Wünsche nach 0.9.1

Sammelliste für die nächste kleine Version. Tim sagt an, Claude trägt ein: der Wunsch in Tims Worten, was der Code heute tut (mit Fundstelle) und wie die Umsetzung aussehen könnte. **Umgesetzt wird erst, wenn Tim „jetzt umsetzen“ sagt**; bis dahin nur ergänzen. Beim Umsetzen gelten die Regeln aus `CLAUDE.md` (Tests zuerst für Logik, Hilfe de/en, Changelog, englischer Katalog), erledigte Punkte werden abgehakt.

Stand: 18.12.2026 – B1–B6 und F1–F3 umgesetzt (Branch `backlog-0.9.2`), F4 offen.

## Übersicht

| Nr. | Art | Kurz | Status |
| --- | --- | --- | --- |
| B1 | Bug | Drop-Ziel beim Drag & Drop zu schwach hervorgehoben | erledigt (0.9.2) |
| B2 | Bug | Drag-Anzeige soll unter der Maus sein | erledigt (0.9.2) |
| B3 | Wunsch | Auswahlfarbe im hellen Schema dunkler | erledigt (0.9.2) |
| B4 | Bug | Beim Löschen springt die Auswahl, bevor die Mail weg ist | erledigt (0.9.2) |
| F1 | Wunsch | Rechtsklick auf Konto: „Alle als gelesen markieren“ über alle Ordner | erledigt (0.9.2) |
| B5 | Bug | Kopf der Ordnerleiste („Franko“) zieht/maximiert das Fenster nicht überall | erledigt (0.9.2) |
| F2 | Wunsch | Hilfe, Tastenkürzel und „Über Franko“ aus dem „…“-Menü nehmen | erledigt (0.9.2) |
| F3 | Wunsch | Version und Build im Reiter „Info“ von „Über Franko“ | erledigt (0.9.2) |
| B6 | Bug | HTML-Mails gehen kaputt, wenn die Einstellungen darüber liegen | erledigt (0.9.2) |
| F4 | Wunsch | Echtes WYSIWYG-Schreiben mit Bildern und Bildgröße, vor 1.0 | entschieden (B), Spike + ADR + Meilenstein |

## B1 – Drop-Ziel mit Akzentfarbe umranden

- [x] **Tim:** „Das Drop-Ziel beim Drag & Drop (Ordner) mit der Highlight-Farbe umranden. Die Hervorhebung ist zu schwach.“
- **Heute:** Ordner und zugeklappter Kontoname bekommen als Ziel `style::card(p.selection, p.accent, radius.medium)` – Fläche in `selection`, Rand nur 1 px in `accent` (`crates/franko-app/src/ui/main_window.rs`, `with_menu` und Kontokopf bei „Zugeklappt nimmt der Kontoname Mails …“; `style::card` hat feste Randbreite 1.0).
- **Umsetzung:** eigener Stil `style::drop_target(p, radius)` mit 2 px Rand in `accent` (Fläche weiter `selection`), an beiden Stellen. Prüfen, dass die Zeile dabei nicht springt (Rand innerhalb der Zeilenhöhe) und im dunklen Schema genauso deutlich ist.
- **Test:** Headless-Bild bzw. Stilwert im Test (Randbreite/-farbe des Ziels während eines Drags).

## B2 – Drag-Anzeige unter dem Mauszeiger

- [x] **Tim:** „Die Drag-&-Drop-Anzeige sollte unter der Maus sein, das wirkt intuitiver.“
- **Heute:** Die Anzeige („3 Nachrichten“ bzw. „Ordner“ in einer Akzent-Pille) steht 14 px rechts und 10 px unter dem Zeiger (`ghost` in `main_window.rs`: `.x(x + 14.0).y(y + 10.0)`), also neben dem Zeiger.
- **Umsetzung (Annahme, beim Umsetzen kurz bestätigen):** Die Pille so legen, dass der Zeiger auf ihr liegt – z. B. Zeiger im linken Bereich der Pille, senkrecht mittig –, als hielte man sie fest.
- **Achtung:** Die Anzeige liegt in einer eigenen Ebene des `stack`. Liegt sie unter dem Zeiger, darf sie die Ziel-Erkennung darunter (Hover auf Ordnern, `data.drag.highlights`) nicht schlucken; sonst wird kein Ordner mehr hervorgehoben. Die Ebene muss für Maus-Ereignisse durchlässig sein, ggf. per Test absichern (Drag über einen Ordner → Ordner bleibt hervorgehoben).
- **Umgesetzt:** Zeiger 12 px vom linken Rand der Pille, senkrecht mittig (`GHOST_GRIP`). Die Ebene hat keine Maus-Interaktion; Iceds `stack` reicht den Zeiger dann an die Ordner darunter weiter (Test `drag_ghost_sits_under_the_pointer_and_the_target_stands_out`).

## B3 – Auswahlfarbe im hellen Schema dunkler

- [x] **Tim:** „Im Light Theme die markierten Mails etwas dunkler darstellen. Also alles, was diese Farbe hat, dunkler – die CI soll ja passen.“
- **Heute:** Token `color.light.selection` = `#E1F0F0` (`docs/design/tokens.json`). Dieselbe Farbe nutzen: ausgewählte Listenzeilen, gewählte Einträge in Ordnerleiste und Einstellungs-Navigation, Drop-Ziel, Chips/Siegel (`crypto_view.rs`), Vorschläge im Verfassen-Fenster, Markierung in Signatur- und Verfassen-Editor, Schlüsselseite.
- **Umsetzung:** nur den Token ändern, damit alles einheitlich bleibt; `DESIGN.md` mitziehen. Kontrast gerechnet (WCAG, Ziel 4,5 : 1 für Text):

  | Kandidat | accentText | text | textSecondary | textTertiary |
  | --- | --- | --- | --- | --- |
  | `#E1F0F0` (heute) | 5,32 | 14,35 | 6,30 | 4,51 |
  | `#D5EAEB` | 4,99 | 13,45 | 5,91 | **4,23** |
  | `#CCE5E6` | 4,72 | 12,75 | 5,60 | **4,00** |

  Vorschlag `#D5EAEB` („etwas dunkler“). Offen: Wo `textTertiary` auf ausgewählten Zeilen steht, fällt es unter 4,5 : 1 – dort auf `textSecondary` wechseln oder Farbe weniger abdunkeln. Dunkles Schema bleibt unverändert.
- **Test:** `layout.rs` prüft gerenderte Farben gegen die Tokens (`rendered_colors_follow_the_tokens`) – läuft mit dem neuen Wert weiter; Hilfe-Screenshots neu erzeugen.
- **Umgesetzt:** `#D5EAEB`; ausgewählte Listenzeilen (Mails, Konversationen, aufgeklappte Mails) zeigen Tertiärtext in `textSecondary` (`Ui::on_selection`). Website (`--sl-color-accent-low`), Konzept, DESIGN.md und Mockups mitgezogen.

## B4 – Beim Löschen erst weiterrücken, wenn die Mail weg ist

- [x] **Tim:** „Wenn ich lösche, die neue Mail erst markieren, wenn die alte weg ist. Im Moment ist direkt die neue markiert, als hätte ich hoch/runter gedrückt, und dann verschwindet die Mail.“
- **Heute:** `execute` in `crates/franko-app/src/app/actions.rs` wählt sofort per `select_after` die nächste Zeile; die gelöschte Zeile bleibt aber in `list.ids`, bis der Cache-Job (`store_job` → `ActionMsg::Applied`) fertig ist und die Liste neu geladen wird. Dazwischen sieht man die alte Mail noch und die Auswahl schon eine Zeile weiter.
- **Umsetzung (Vorschlag):** Die betroffenen Zeilen im selben Schritt aus der angezeigten Liste nehmen, in dem die nächste gewählt wird (optimistisch, wie Verschieben); das Neuladen nach `Applied` bestätigt nur noch. Alternative: Auswahl erst nach `Applied` setzen – wirkt aber träger. Gilt für alles, was Mails aus der Ansicht nimmt (Löschen, Archiv, Spam, Verschieben), nicht nur für Löschen; Rückgängig muss die Zeilen wieder zeigen.
- **Test (zuerst):** Liste mit drei Mails, mittlere löschen → im selben Update ist sie aus `list.ids` verschwunden und die folgende gewählt; Rückgängig bringt sie zurück.
- **Umgesetzt:** `ListState::hide` nimmt die Mails im selben Schritt aus der Liste, in dem die nächste gewählt wird, und hält sie auch aus Ladevorgängen heraus, die vorher losgingen; `ActionMsg::Applied` gibt die Liste wieder frei (Rückgängig, Fehler).

## F1 – Konto-Kontextmenü: „Alle als gelesen markieren“

- [x] **Tim:** „Der Rechtsklick auf ein Konto sollte auch ‚Alle als gelesen markieren‘ anbieten, über alle Ordner hinweg.“
- **Heute:** Das Kontomenü hat **Sonderordner …** und **Alle Ordner anzeigen** (`main_window.rs`, Kontokopf). **Alle als gelesen markieren** gibt es nur je Ordner (`FolderVerb::MarkAllSeen` → `Store::queue_mark_all_seen`, Aktion `Action::MarkAllSeen { folder, uidvalidity }` in `franko-core/src/action.rs`); ohne Rückgängig.
- **Umsetzung:** neuer Eintrag im Kontomenü, der für jeden Ordner des Kontos `queue_mark_all_seen` in die Warteschlange stellt (ein Store-Job, dann `QueueChanged` an die Engine).
- **Offen, beim Umsetzen klären:**
  - Welche Ordner: alle synchronisierten oder auch nicht abonnierte? Vorschlag: alle Ordner, die Franko für das Konto kennt, außer Entwürfe/Postausgang.
  - Rückgängig: Die Regel „keine Bestätigung für umkehrbare Aktionen, stattdessen Rückgängig“ – der Ordner-Eintrag hat heute weder Rückfrage noch Rückgängig. Für das ganze Konto wäre Rückgängig gut (gemerkte UIDs je Ordner, `\Seen` wieder entfernen); Aufwand prüfen.
- **Hilfe:** `ordnen/sonderordner.md` (Rechtsklick auf das Konto) und ggf. `lesen/mails-lesen.md`, de/en; englischer Eintrag „Alle als gelesen markieren“ gibt es schon.
- **Umgesetzt:** alle wählbaren Ordner des Kontos mit ungelesenen Mails (auch Spam, Papierkorb, Entwürfe – „über alle Ordner hinweg“); noch nie abgeglichene Ordner bleiben außen vor. `Store::queue_mark_all_seen` liefert die bis eben ungelesenen Mails, Rückgängig entfernt `\Seen` genau dort. Gleicher Weg für den Ordner-Eintrag, der dadurch ebenfalls Hinweisleiste und Rückgängig bekommt.

## B5 – Kopf der Ordnerleiste als Fenstergriff

- [x] **Tim:** „Der Ordnerlisten-Kopf (da, wo Franko steht) sollte auch das Fenster verschieben (oder maximieren/minimieren).“
- **Heute:** Mit eigener Fensterleiste (Ordnerleiste links) ist nur der Block aus Logo und Schriftzug ein Griff (`folder_pane` in `main_window.rs`: `drag_area(brand, …)`). Der Container um `brand` ist nur so breit wie sein Inhalt, und die Spalte der Ordnerleiste hat links und rechts `gap(2)` Innenabstand – die freie Fläche rechts neben „Franko“ und die Ränder reagieren nicht. Ordnerleiste rechts oder ausgeblendet: Dort gibt es keinen Kopf, die Aktionsleiste ist der Griff.
- **Umsetzung:** Kopf über die ganze Breite der Ordnerleiste ziehen (`width(Fill)`, außerhalb des seitlichen Innenabstands), sodass die ganze Fläche wie die Aktionsleiste wirkt: Ziehen verschiebt, Doppelklick maximiert/stellt wieder her, Rechtsklick öffnet das Fenstermenü des Systems (`WindowCmd::Drag`, `ToggleMaximize`, `Menu` – macht `drag_area` schon). Minimieren bleibt beim Knopf in der Ecke (per Doppelklick ist es unüblich), sofern Tim nichts anderes will. Mit Systemleiste ändert sich nichts.
- **Test:** Headless: Druck auf die Fläche rechts neben „Franko“ meldet `Message::Window(_, WindowCmd::Drag)`, Doppelklick `ToggleMaximize`.

## F2 – „…“-Menü ohne Hilfe, Tastenkürzel und „Über Franko“

- [x] **Tim:** „Tastenkürzel, ‚Über Franko‘ und Hilfe aus dem Drei-Punkte-Menü entfernen. In den Einstellungen reicht es.“
- **Heute:** `overflow_menu` in `main_window.rs` hängt nach den übergelaufenen Knöpfen, **Endgültig löschen**, **Ordnerleiste ein-/ausblenden** (und ohne Ordnerleiste **Einstellungen**) noch **Hilfe (F1)**, **Tastenkürzel** und **Über Franko** an. Seit 0.9.1 stehen **Hilfe** und **Über Franko** auch unten in der Einstellungs-Navigation.
- **Umsetzung:** die drei Einträge streichen; die Konstanten `HELP`/`ABOUT` nutzt die Einstellungs-Navigation weiter, `SHORTCUTS` nur prüfen, ob noch gebraucht (sonst samt englischem Katalogeintrag entfernen, falls nirgends sonst benutzt).
- **Folgen, beim Umsetzen beachten:**
  - **F1** bleibt im Hauptfenster (Hilfe zur Oberfläche); Einstellungen sind immer erreichbar (Zahnrad unten in der Ordnerleiste bzw. ohne Ordnerleiste im „…“-Menü, **Strg+,**).
  - Die Hilfeseite **Tastenkürzel** (`referenz/tastenkuerzel/`) bleibt erreichbar: Einstellungsseite **Tastenkürzel** → **Hilfe** bzw. F1 führt schon dorthin (`help.rs`).
  - Hilfe de/en: `erste-schritte/oberflaeche.md` (Abschnitt „Hilfe und ‚Über Franko‘“) und `docs/plan/HILFE-ANNAHMEN.md` (Eintrag „Über Franko ist erreichbar“) anpassen.
- **Test:** `layout.rs` (`overflow_menu_opens_at_its_button_in_any_width`) sucht heute „Über Franko“ im Menü – auf einen bleibenden Eintrag (z. B. **Endgültig löschen**) umstellen; neuer Test, dass die drei Einträge fehlen.

## F3 – Version und Build im Reiter „Info“

- [x] **Tim:** „Versionsnummer und Build mit in ‚Info‘ aufnehmen.“
- **Heute:** Das Fenster **Über Franko** zeigt im Kopf über den Reitern „Version 0.9.1 · Commit … · Build …“ und darunter Plattform, Grafik, Lizenz (`about_window.rs`, `view`). Der Reiter **Info** (`info`) enthält nur die Kurzbeschreibung, den Lizenzsatz und den MIT-Text.
- **Umsetzung (Annahme, beim Umsetzen kurz bestätigen):** Im Reiter **Info** oben Version und Build (Datum, ggf. Tag, Commit) als eigene, gut lesbare Zeilen aufnehmen, z. B. kleine Tabelle „Version · Build · Commit“. Offen: ob die Zeile im Kopf dann bleibt oder kürzer wird (nur noch „Version 0.9.1“).
- **Hilfe:** `erste-schritte/oberflaeche.md` und `ueber/lizenzen.md` (de/en) nennen, was **Über Franko** zeigt; Bild `franko-about-*.png` neu erzeugen. Neue Beschriftungen in den englischen Katalog.
- **Umgesetzt:** kleine Tabelle Version · Build · Commit oben im Reiter **Info**; die Zeile im Kopf bleibt unverändert (sie gilt auch für den Reiter **Lizenzen**).

## B6 – HTML-Mails kaputt, wenn die Einstellungen darüber liegen

- [x] **Tim:** „HTML-Nachrichten gehen kaputt, wenn die Einstellungen darüber liegen …“ Bildschirmfotos (17.12.2026): Nach dem Öffnen der Einstellungen zeigt die Vorschau nur noch einen schmalen Streifen der Mail oben links, der Rest ist weiß – auch nach dem Schließen der Einstellungen. Fenster verbreitern holt die Breite zurück, unten bleibt die Mail abgeschnitten.
- **Ursache (aus den Bildern nachgerechnet, sehr wahrscheinlich):** Ein neues Fenster zeichnet das **Hauptfenster**, bis sein Öffnen gemeldet ist. `window_view` in `app.rs`: „Fenster, deren Öffnen noch nicht gemeldet ist, sind das Hauptfenster“ (`Some(WindowKind::Main) | None => self.main_view()`), und `OpenSettings` verwirft die Id aus `window::open` (`let (_, open) = …`) und trägt die Art erst mit `Message::WindowOpened` ein. In den ersten Bildern des Einstellungsfensters (1000 × 700) liegt also eine zweite Vorschau mit derselben HTML-Ansicht (`Pane::Preview`). Deren Widget meldet seine Breite und seine sichtbaren Kacheln:
  - Breite: 1000 − 765 (Ordnerleiste und Liste) − 2 × 32 Rand = **171 px** → die Mail wird für 171 px neu gesetzt. Genau so breit ist der Streifen auf den Bildern.
  - Höhe 700 → sichtbar nur Kachel 0 → `HtmlMsg::Visible(0, 0)`; nach dem Neu-Layout wird nur Kachel 0 gezeichnet. Eine Kachel ist 512 px hoch (`TILE_HEIGHT`); die Mail endet auf den Bildern genau 512 px unter ihrem Anfang.
  - Das echte Hauptfenster meldet nichts nach, weil sein Widget nur Änderungen seiner *eigenen* letzten Meldung weitergibt (`State.width`, `State.range` in `html_view.rs`). Verbreitern ändert seine Breite → neues Layout in richtiger Breite, aber der Bereich bleibt „Kachel 0“ → unten abgeschnitten.
  - Seit 0.9.1 deutlicher: Bei 760 px Breite blieb für die Vorschau im Schatten-Hauptfenster kaum Platz.
- **Betrifft vermutlich jedes Fenster**, das über diesen Weg aufgeht, solange im Hauptfenster eine HTML-Mail offen ist: Einstellungen, Über Franko, Mail-Fenster, Passwortabfrage, Konto einrichten.
- **Umsetzung:**
  1. Die Id aus `window::open` sofort in `self.windows` eintragen (alle Stellen, auch das Hauptfenster beim Start), und für unbekannte Fenster nichts zeichnen (`space()`) statt der Hauptansicht.
  2. Absicherung in `html_view.rs`: Breite und sichtbaren Bereich gegen das Modell prüfen (gesetzte Breite `content_width`, vorhandene Kacheln) statt nur gegen die letzte eigene Meldung, damit sich die Ansicht selbst heilt, falls doch einmal eine fremde Meldung dazwischenkommt.
- **Test (zuerst):** Simulator: HTML-Mail in der Vorschau, dann ein Fenster öffnen, ohne dass `WindowOpened` schon verarbeitet ist, und dessen Ansicht zeichnen → Layoutbreite und Kachelbereich der Vorschau bleiben unverändert. Zweiter Test: Nach einer fremden `Visible(0, 0)`-Meldung fordert das Hauptfenster beim nächsten Zeichnen wieder alle sichtbaren Kacheln an.
- **Umgesetzt:** Beide Schritte. Fenster tragen ihre Art ab `window::open` (`Franko::open_window`, `opening`), unbekannte Fenster zeichnen nichts; das HTML-Widget meldet gegen das Modell (`html_view::Known`). Tests `opening_a_window_leaves_the_preview_alone`, `preview_heals_after_a_foreign_report`.

## F4 – Echtes WYSIWYG-Schreiben mit Bildern und Bildgröße (vor 1.0)

- [ ] **Tim:** „Schreiben in HTML inklusive Bildern und Bildgrößen-Anpassung.“
- **Heute:** Das Verfassen-Fenster hat *Nur Text* und *Formatiert*. *Formatiert* ist Markdown im Iced-`text_editor` mit kleiner Leiste (fett, kursiv, Listen, Links, Zitat), versendet als `multipart/alternative` (Text + HTML über `pulldown-cmark`). Bilder gehen nur als Anhang; `multipart/related` mit `cid:`-Bildern baut Franko nicht (lesen kann es sie, Konzept „`multipart/related` (`cid:`)“). Das Konzept schließt einen WYSIWYG-HTML-Editor für V1 ausdrücklich aus („Ein voller WYSIWYG-HTML-Editor ist nicht Teil von V1“, Risiko „Kein formatierter Rich-Text-Editor in Iced“; ADR 0007, Option C „eigener Editor: sehr großer Aufwand“).
- **Folge:** Abweichung vom Konzept → **ADR nötig**; danach Konzept, Hilfe und Roadmap nachziehen.
- **Optionen (für die ADR):**

  | Option | Was der Nutzer sieht | Aufwand | Risiko |
  | --- | --- | --- | --- |
  | A: Markdown bleibt Quelle, Bilder dazu | Bild per Knopf **Bild einfügen**, Drag & Drop oder Einfügen aus der Zwischenablage; im Text steht ein Platzhalter (`![Name](bild-1)`), daneben bzw. darunter eine Live-Vorschau der HTML-Mail (Blitz, wie beim Lesen). Größe über ein Menü am Bild (Klein · Mittel · Groß · Original, oder Breite in %) und/oder Ziehen in der Vorschau | mittel | Editor bleibt Markdown, kein „echtes“ WYSIWYG |
  | **B: Echter WYSIWYG-Editor** | Schreiben direkt in der formatierten Ansicht, Bild anfassen und ziehen | sehr groß: eigenes Widget mit Cursor, Auswahl, IME, Rückgängig, Rechtschreibung, Barrierefreiheit | hoch; Iced hat keinen Rich-Text-Editor |
  | C: Fremde Editor-Komponente (Web-Engine) | WYSIWYG wie im Browser | groß | widerspricht „kein JavaScript“ und Blitz kann nicht editieren; Lizenzen |

  **Entscheidung (Tim, 17.12.2026): B – echtes WYSIWYG, auf jeden Fall vor V1** („So ist das ja nur was für Nerds.“). A und C entfallen.
- **Was das bedeutet:**
  - Weicht vom Konzept ab (Funktionstabelle, „Editor, zwei Modi“, Risiko „Kein formatierter Rich-Text-Editor in Iced“, Entscheidungstabelle „Formatiert schreiben: Markdown-basiert“) und von ADR 0007 (Option C dort verworfen). Neue ADR „WYSIWYG-Editor“ mit Verweis auf 0007; Konzept nachziehen.
  - Großer Umfang → **eigener Meilenstein vor M15/1.0** (Vorschlag: M16 „WYSIWYG-Editor“, `docs/plan/meilensteine/`), Roadmap und Hinweis „1.0 folgt nach …“ in README/Hilfe anpassen. 1.0 verschiebt sich entsprechend.
- **Vorgehen:**
  1. **Spike** (`spikes/wysiwyg`, wie `spikes/editor` für ADR 0007): eigenes Iced-Widget auf Basis von Iceds `Paragraph`/`rich_text`-Spans bzw. cosmic-text. Prüfen: Cursor und Auswahl über Absätze, Treffer per Maus (`hit_test`), Tastatur (Pfeile, Pos1/Ende, Strg+Pfeil, Shift-Auswahl), **IME** (Iced 0.14 `InputMethod`, tote Tasten, Kompositionen), Zwischenablage (Text und HTML), Rückgängig/Wiederholen, Leistung bei langen Mails, Bild als Block mit Ziehgriffen zur Größenänderung. Vorher nach vorhandenen Rust-Crates für Rich-Text-Bearbeitung suchen (nur erlaubte Lizenzen) und in der ADR bewerten.
  2. **ADR** mit Spike-Ergebnis, Optionen (eigenes Widget, Crate, Upstream-Beitrag zu Iced) und Folgen.
  3. **Meilenstein-Datei** mit Abnahmekriterien als Testfälle.
- **Umfang (Skizze für den Meilenstein):**
  - **Dokumentmodell** ohne I/O (in `franko-core` oder neuem Crate, testgetrieben): Blöcke (Absatz, Überschrift, Liste, Zitat, Bild, Signatur), Inline-Läufe (fett, kursiv, unterstrichen, durchgestrichen, Link, ggf. Farbe/Größe – Umfang in der ADR festlegen), Operationen (Einfügen, Löschen, Formatieren, Aufteilen/Verbinden von Blöcken) mit Rückgängig.
  - **Editor-Widget:** Darstellung, Cursor, Auswahl, Tastatur, IME, Zwischenablage, Kontextmenü; Formatleiste wie heute (fett, kursiv, Listen, Link, Zitat, Bild) plus Kürzel Strg+B/I/K/U.
  - **Rechtschreibung:** Weil das Widget selbst zeichnet, sind Wellenlinien möglich (ADR 0007 musste auf Farbe ausweichen) – Kontextmenü mit Vorschlägen übernehmen.
  - **Bilder:** einfügen per Knopf, Drag & Drop, Einfügen aus der Zwischenablage; Größe per Ziehgriff (Seitenverhältnis fest) und Menü (Klein · Mittel · Groß · Original); beim Senden auf die gewählte Größe herunterrechnen (Vorgabe z. B. höchstens 1600 px, `image` 0.25 schon im Workspace, MIT/Apache-2.0), EXIF-Drehung anwenden, Metadaten (GPS) entfernen. Formate PNG, JPEG, GIF, WebP.
  - **Ausgabe:** HTML aus dem Modell (kleine, saubere Teilmenge, Inline-Styles für Mailprogramme) + Textfassung, `multipart/alternative` mit `multipart/related` (Bilder mit `Content-ID`). Signieren/Verschlüsseln (PGP/MIME, S/MIME) mit dieser Struktur prüfen.
  - **Einlesen:** Entwürfe wieder öffnen (eigenes HTML → Modell, verlustfrei), Antworten und Weiterleiten von HTML-Mails (fremdes HTML → Modell, so gut es geht; was das Modell nicht kann, als unveränderbarer Zitatblock in Blitz-Darstellung?) – in der ADR entscheiden.
  - **Modi:** *Nur Text* bleibt. *Formatiert* wird zum WYSIWYG-Editor; Markdown-Eingabe evtl. als Schnellformat (`**fett**` wird fett) behalten. Einstellung `editor = "formatted"` je Identität bleibt gültig; vorhandene Markdown-Entwürfe beim Öffnen umwandeln.
  - **Signaturen** (Signaturen-Seite der Einstellungen) im selben Editor, damit sie formatiert sein und Bilder enthalten können – Umfang in der ADR.
  - **Hilfe** de/en: `schreiben/verfassen.md`, `schreiben/identitaeten-und-signaturen.md`, Tastenkürzel; `HILFE-ANNAHMEN.md`; Screenshots.
- **Offen für die ADR:** Umfang der Formatierung (Schriftgröße, Farben, Tabellen?), Umgang mit fremdem HTML beim Antworten, Barrierefreiheit (Iced hat kaum Screenreader-Anbindung), Grenze für Bildgröße pro Mail.

