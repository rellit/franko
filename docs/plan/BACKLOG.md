# Backlog: Bugs und Wünsche nach 0.9.1

Sammelliste für die nächste kleine Version. Tim sagt an, Claude trägt ein: der Wunsch in Tims Worten, was der Code heute tut (mit Fundstelle) und wie die Umsetzung aussehen könnte. **Umgesetzt wird erst, wenn Tim „jetzt umsetzen“ sagt**; bis dahin nur ergänzen. Beim Umsetzen gelten die Regeln aus `CLAUDE.md` (Tests zuerst für Logik, Hilfe de/en, Changelog, englischer Katalog), erledigte Punkte werden abgehakt.

Stand: 23.12.2026 – B1–B6 und F1–F3 umgesetzt (0.9.2), B8–B12 und F4 (M16, ADR 0021) umgesetzt (0.10.0), F5 und F6 umgesetzt (0.10.1), B7 und B13 umgesetzt (0.12.0).

## Übersicht

| Nr. | Art | Kurz | Status |
| --- | --- | --- | --- |
| B1 | Bug | Drop-Ziel beim Drag & Drop zu schwach hervorgehoben | erledigt (0.9.2), wirkt nicht – siehe B8 |
| B2 | Bug | Drag-Anzeige soll unter der Maus sein | erledigt (0.9.2) |
| B3 | Wunsch | Auswahlfarbe im hellen Schema dunkler | erledigt (0.9.2) |
| B4 | Bug | Beim Löschen springt die Auswahl, bevor die Mail weg ist | erledigt (0.9.2) |
| F1 | Wunsch | Rechtsklick auf Konto: „Alle als gelesen markieren“ über alle Ordner | erledigt (0.9.2) |
| B5 | Bug | Kopf der Ordnerleiste („Franko“) zieht/maximiert das Fenster nicht überall | erledigt (0.9.2) |
| F2 | Wunsch | Hilfe, Tastenkürzel und „Über Franko“ aus dem „…“-Menü nehmen | erledigt (0.9.2) |
| F3 | Wunsch | Version und Build im Reiter „Info“ von „Über Franko“ | erledigt (0.9.2) |
| B6 | Bug | HTML-Mails gehen kaputt, wenn die Einstellungen darüber liegen | erledigt (0.9.2) |
| F4 | Wunsch | Echtes WYSIWYG-Schreiben mit Bildern und Bildgröße, vor 1.0 | erledigt (0.10.0, M16) |
| B7 | Bug | HTML-Mails verlieren Inhalt: Blitz verwirft Tabellenzellen mit `display:block` (37 % der Mails bei 480 px, 16 % bei 800 px) | erledigt (0.12.0) |
| B8 | Bug | Zielordner beim Verschieben per Drag & Drop hat keinen sichtbaren Akzentrahmen (B1 wird vom Hover übermalt); Ordnerzeilen laufen unter der Bildlaufleiste durch | erledigt (0.10.0) |
| B9 | Bug | Mail-Fenster ohne eigene Verschiebe-Knöpfe („Sonderaktionsleiste“), Alt+1…9 wirkungslos | erledigt (0.10.0) |
| B10 | Wunsch | Linux: „Kein Wörterbuch installiert“ ohne Hinweis, was zu installieren ist; Sprache im Verfassen-Fenster nicht umstellbar | erledigt (0.10.0) |
| B11 | Bug | In der Mail-Ansicht lässt sich kein Text markieren und kopieren – auch nicht in der Textfassung, die die Hilfe dafür empfiehlt | erledigt (0.10.0) |
| B12 | Bug | Formatiert schreiben: fett, kursiv, unterstrichen wirken nicht, wenn nur ein Teil eines Worts markiert ist | erledigt (0.10.0) |
| F5 | Wunsch | Gemeinsame Ansicht unter **Allgemein** ein- und ausschalten und ihre Ordner wählen; je Konto nur noch, ob es dazugehört | erledigt (0.10.1) |
| F6 | Wunsch | Kontoname in den Einstellungen nachträglich ändern (Stift neben dem Namen) | erledigt (0.10.1) |
| B13 | Bug | Zahl am Symbol in der Taskleiste zählt dauerhaft hoch | erledigt (0.12.0) |
| F7 | Wunsch | Gmail: App-Passwort erklären und zur Google-Seite führen | umgesetzt, noch nicht veröffentlicht |
| F8 | Wunsch | Reihenfolge der Konten ändern | umgesetzt, noch nicht veröffentlicht |
| F9 | Wunsch | Klappzustand von Konten und Ordnern merken (Ordner zuklappen ist neu) | umgesetzt, noch nicht veröffentlicht |
| F10 | Wunsch | Eigene Google-Client-ID, damit „Im Browser anmelden“ ohne App-Passwort geht | offen, langfristig |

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
- [x] **Spike** `spikes/wysiwyg` (21.12.2026): eigenes Widget auf Iced-`Paragraph`/cosmic-text, 13 Prüfungen grün (Darstellung inkl. Wellenlinie, Klick, Tastatur über Umbrüche und Blöcke, Listen, Auswahl über Blöcke, IME-Ereignisse, Bild mit Ziehgriff, Rückgängig, Kopieren, 2000 Absätze: 0,5 ms je Tastendruck). Ergebnis und bewertete Optionen (parley, cosmic-text-Editor, vorhandene Crates) in **ADR 0021**.
- [x] **ADR 0021** (vorgeschlagen) und **Meilenstein M16** (`docs/plan/meilensteine/M16-wysiwyg-editor.md`), Roadmap, Konzept, README und Startseite der Hilfe nachgezogen.
- [x] **Tim:** „Vorschläge passen“ (21.12.2026) – Umfangsvorschläge in ADR 0021 bestätigen oder ändern – vor allem Formatierung ohne Schriftgröße/Farben/Tabellen, Antworten auf HTML-Mails mit dem Original als unveränderbarem Zitat, neue Abhängigkeit `arboard` für HTML/Bilder in der Zwischenablage, Signaturen mit Bild. Danach ADR auf „angenommen“ und M16 beginnen.

## B7 – HTML-Mails verlieren Inhalt (Tabellenzellen mit `display:block`)

- [x] **Tim:** „Check mal die HTML-Ansicht, diese Mail kann nicht als HTML gerendert werden.“ (Newsletter eines US-Dienstes, 18.12.2026) – „Liegt an der Größe.“ Bildschirmfotos: Bei schmaler Vorschau zeigt die HTML-Fassung nur einen blauen Balken und die Fußzeile (Logo, Website, Blog, FAQ); bei breiterer Vorschau ist alles da.
- **Nachgeprüft:** Die Mail ist sauber (`multipart/alternative`, Text base64 + HTML quoted-printable); `franko-mime` liefert das HTML unverändert, der Cache-Blob gleicht der Rohmail, die Engine stürzt nicht ab (Protokoll ohne Warnung). Blitz-Adapter allein: bei 640 px und breiter 1076 px hoch (mit Bildern 1574 px) und vollständig, bei 320–560 px nur noch rund 260 px – unabhängig von Skalierung (1–2) und Schriften.
- **Ursache:** Die Mail ist ein übliches Newsletter-Template (Beefree). Unter 620 px schaltet eine Media-Query die Spalten auf Stapeln um: `@media (max-width:620px){ .stack .column{display:block} … }` – die Spalten sind `<td class="column …">`. Browser packen Kinder einer Tabellenzeile, die keine Zellen sind, in eine **anonyme Zelle** (CSS 2.1, 17.2.1) und stapeln sie. Blitz baut keine anonymen Tabellenboxen: `collect_table_cells` in `blitz-dom` (`src/layout/table.rs`, Zweig `DisplayInside::Flow | …` mit dem Kommentar „Probably a table caption: ignore“) lässt solche Kinder samt Inhalt weg. Gegenprobe: nur die Regel `.stack .column{display:block}` entfernt → bei 560 px wieder vollständig (1534 px). In 0.3.0-beta.7 wie auf Blitz `main` (18.12.2026) unverändert; ein Blitz-Update hilft nicht.
- **Betrifft** viele Mails, nicht nur Newsletter. Scan aller 1098 HTML-Mails im lokalen Cache (18.12.2026, Blitz-Adapter ohne externe Inhalte, Sonde zählt Text in Tabellenkindern, die Blitz verwirft):
  - **480 px:** 404 Mails (37 %) verlieren Inhalt, 250 davon mehr als die Hälfte ihres Textes; 106 Absender. Beispiel: ein täglicher Nachrichten-Newsletter (`td.responsive-td {display:block}`) wird komplett leer (1 px hoch).
  - **800 px:** 179 Mails (16 %), 61 mit mehr als halbem Textverlust; 38 Absender. Hier hilft auch eine breite Vorschau nicht: **GitHub-Benachrichtigungen** (`td.d-block`, inline `display: block !important`) zeigen nur Überschrift und Fußzeile – Status, Jobs und Fehler fehlen –, ebenso Transaktionsmails nach dem verbreiteten Template „Really Simple Responsive HTML Email“ (`td.container {display:block}`, z. B. eine Support-Antwort: 16 px hoch) und Mails großer Plattformen (Werbe-, Shop- und Netzwerk-Benachrichtigungen).
  - Andere Fehlerklassen fielen kaum auf: keine Abstürze im Release-Build (3 Mails eines Absenders lösen bei 800 px nur eine `debug_assert!` in Taffy aus, `ScrollableOverflow::new`), keine Ausreißer bei der Rechenzeit. **Nebenbefund, offen:** Mails eines Absenders mit Stripo-Template (8 Stück) laufen bei 480 px rechts aus dem Bild, statt umzubrechen; Ursache noch nicht geklärt (Mobilregeln sind vorhanden), vor einer eigenen Nummer gegen einen Browser prüfen.
- **Umsetzung (Vorschlag):** Im Blitz-Adapter (`crates/franko-html/src/blitz.rs`) anonyme Tabellenboxen nachbauen, solange Blitz das nicht kann:
  1. Nach dem Stylen (`resolve_at_time_origin`) den Baum durchgehen. Unter jeder Tabellenzeile Läufe von Kindern sammeln, die Blitz verwerfen würde (Element mit `display` ≠ `none`, nicht absolut positioniert, kein Tabellenteil); unter Tabelle/Zeilengruppe ebenso.
  2. Jeden Lauf per `doc.mutate()` in ein Hüllelement mit `style="display:table-cell"` verschieben (unter Tabelle/Zeilengruppe zusätzlich eine Hülle `display:table-row`). Eigener Elementname (z. B. `franko-cell`), damit Autorenregeln wie `td {…}` nicht greifen – wie eine anonyme Box.
  3. Neu stylen; den Durchgang in der bestehenden Schleife für nachgeladene Stylesheets wiederholen, weil externes CSS `display` ändern kann.
  - Braucht `stylo` (Paket `stylo`, Crate `style`, `=0.25.0` wie Blitz) als direkte Abhängigkeit von `franko-html`, um `display` zu lesen. Keine neue Crate im Baum, MPL-2.0 ist für die Stylo-Familie freigegeben (ADR 0002, `deny.toml`).
  - Einfachere Rückfallebene, falls das Umhängen in Blitz Ärger macht: den betroffenen Zellen `display: table-cell !important` als Inline-Stil geben – Inhalt sichtbar, Spalten dann aber nebeneinander statt gestapelt.
- **Test (zuerst):** in `crates/franko-html/tests/engine.rs` ein Template-Nachbau mit `@media (max-width:620px){ .stack .column{display:block} }` und zwei farbigen Spalten: bei 480 px beide Farben sichtbar und gestapelt (Höhe ≈ Summe), bei 700 px nebeneinander; dazu `td{display:inline-block}` und eine Tabelle mit `display:block`-Kind unter `tbody`. Korpus-Snapshots (700 px) dürfen sich nicht ändern. Danach den Cache-Scan wiederholen (Ziel: keine verworfenen Tabellenkinder mehr) und eine GitHub-Benachrichtigung sowie einen Newsletter mit `td.responsive-td` als synthetische Mails im Korpus nachbauen.
- **Upstream:** Issue bei DioxusLabs/blitz mit Minimalbeispiel `<table><tr><td style="display:block">A</td></tr></table>`; den Workaround entfernen, sobald Blitz anonyme Tabellenboxen kann.
- **Tim (21.12.2026):** „this html mail does not show correctly, when preview pane is to narrow. we have to detect that and add scrollbars instead“ – ein weiterer Newsletter (Spalten als `<th>` in 600-px-Tabellen, `@media (max-width: 600px){ … {display: block !important} }`): bei 380 px Vorschau nur 10 px hoch, ab 620 px vollständig.
- **Umgesetzt (Teil, Rückfall statt anonymer Tabellenboxen):**
  - **Erkennen** (`crates/franko-html/src/blitz.rs`, `Shown`): Text außerhalb von `display: none` gegen Text in den Absätzen des Layouts. Fehlt mehr als ein Fünftel, ist die Fassung zerfallen. Was eine Mail schmal selbst ausblendet (Korpus `06-dunkel-media`), zählt nicht – ein Vergleich nur der Höhen oder Textmengen schmal/breit hätte diese Mail fälschlich breit gezeigt.
  - **Rückfall:** Ist die Anzeige schmaler als `WIDE` (680 px), hat die Mail `@media`-Regeln und zerfällt sie, layoutet der Adapter sie zusätzlich in 680 px und nimmt diese Fassung, wenn sie mehr Text zeigt. Sonst bleibt es bei einem Layout.
  - **Breite des Inhalts:** `Measured::width` bzw. `Layout::content_width` (Überlauf des Wurzelelements, höchstens `MAX_WIDTH` = 4000 px); so breit sind die Kacheln. Ragt eine Mail über den Rand, wird sie nicht mehr abgeschnitten (Korpus `10-lange-urls-pre` bei 700 px: 922 px breit, Snapshot erneuert). Das deckt auch den Nebenbefund mit dem Stripo-Template ab, soweit er Überlauf ist.
  - **Anzeige** (`crates/franko-app/src/ui/html_view.rs`): scrollt selbst waagerecht – Griff wie bei der senkrechten Leiste (Farben über `Ui::grip_colors`) am unteren Rand des sichtbaren Teils, Klick in die Leiste, Umschalt+Mausrad, waagerechtes Wischen (schräg: den senkrechten Teil übernimmt der umgebende Bildlauf). Gemeldete Punkte (Links, Auswahl) sind Punkte im Dokument; eine neue Mail steht wieder am linken Rand. Die Kacheln liegen in einer eigenen Ebene, weil tiny-skia den `clip` von `draw_image` nicht beachtet. Im Editor wird ein breiteres zitiertes Original abgeschnitten statt gestaucht.
  - **Tests:** `franko-html/tests/engine.rs` (`mail_that_falls_apart_when_narrow_is_laid_out_wide`, `text_the_mail_hides_when_narrow_keeps_the_narrow_layout`, `content_wider_than_the_view_widens_the_tiles`), `ui/html_view.rs` (Leiste, Mausrad), `tests/html.rs` (`html_view_scrolls_sideways`). Hilfe de/en: `lesen/mails-lesen.md`.
- **Umgesetzt (Rest, 23.12.2026):** `crates/franko-html/src/tables.rs` hüllt Kinder einer Tabellenzeile, die keine Zellen sind, nach dem Stylen in eine eigene Zelle – der Vorschlag oben. Geprüft an 1282 HTML-Mails aus dem lokalen Cache: Bei 380, 480 und 800 px verliert keine mehr Text.
- **Mindestbreite (Tims Idee):** Den Rückfall auf 680 px mit waagerechter Leiste gibt es weiter als Sicherheitsnetz. Eine feste Mindestbreite für alle Mails wäre schlechter: Mails, die sich sauber anpassen, müsste man dann auch seitlich scrollen. Von den 1282 Mails sind 119 (380 px), 128 (480 px) bzw. 32 (800 px) breiter als die Vorschau und bekommen die Leiste.

## B8 – Zielordner beim Verschieben sichtbar mit Akzentfarbe umranden

- [x] **Tim:** „Beim Verschieben von Nachrichten bitte den Zielordner mit der Akzentfarbe umranden. Das Ziel muss sichtbarer sein.“ (21.12.2026)
- **Heute:** B1 (0.9.2) legt um den Ordnerknopf einen `container` mit `style::drop_target` (Fläche `selection`, 2 px Rand in `accent`) – in `with_menu` und beim zugeklappten Kontonamen in `account_section` (`crates/franko-app/src/ui/main_window.rs`). Ein Container malt Fläche und Rand **unter** seinen Inhalt. Der Inhalt ist der Knopf mit `style::nav_item`, und über dem liegt beim Ziehen der Zeiger: Status `Hovered`, `nav_item` füllt die ganze Zeile mit `border_soft` (gleicher Radius) und übermalt Rand und Auswahlfläche. Zu sehen ist nur der graue Hover-Schatten wie bei jedem Überfahren. Gleiches gilt für den Kontonamen und für den gerade gewählten Ordner als Ziel (dort deckt die Auswahlfläche von `nav_item` den Rand).
- **Warum der Test grün war:** `drag_ghost_sits_under_the_pointer_and_the_target_stands_out` (`crates/franko-app/tests/actions.rs`) zeichnet das Bild in einem frischen Simulator **ohne** Zeiger – kein Hover, Rand sichtbar. Gegenprobe 21.12.2026 mit derselben Szene und Zeiger über „Papierkorb“: ohne Zeiger 4 Akzent-Pixel links der Beschriftung, mit Zeiger 0; im Bild nur grauer Schatten statt Rahmen und Auswahlfläche.
- **Umsetzung (Vorschlag):** Den Rahmen vom Knopf selbst zeichnen lassen statt von einer Hülle darunter: neuer Knopfstil `style::drop_target_item(p, radius)` (Fläche `selection`, 2 px Rand in `accent`, Text `accent_text`, in **jedem** Status, also auch `Hovered`/`Pressed`). In `account_section` beim Bauen der Ordnerzeile `data.drag.highlights(source)` abfragen und dann diesen Stil statt `nav_item` setzen; ebenso beim zugeklappten Kontonamen. Die Hülle in `with_menu` und am Kontokopf sowie `style::drop_target` entfallen. Der Rand liegt innerhalb der Zeilenhöhe, die Zeile springt nicht. Falls es dann noch zu schwach wirkt: Ziel ganz in `accent` mit Text `on_accent` (wie die Drag-Pille) – erst nach Ansehen entscheiden.
- **Test (zuerst):** Den bestehenden Test so ändern, dass das Bild im selben Simulator mit Zeiger über dem Ziel entsteht (`point_at` + `CursorMoved`, dann `snapshot`) – heute rot. Prüfen: Randbreite 2 px in `accent` links und Fläche `selection` in der Zeile; dasselbe für den zugeklappten Kontonamen und für den gerade gewählten Ordner als Ziel; im dunklen Schema einmal mit.
- **Nachtrag Tim (21.12.2026):** „Wenn du dir den Screen ansiehst, siehst du, dass die Scrollbar nicht das Letzte im Fenster rechts ist. Die Knöpfe ragen darunter. Das sieht kaputt aus. Die Scrollbar sollte neben den Knöpfen sitzen bzw. die Knöpfe vor der Scrollbar enden. Wenn sie nicht mehr kleiner werden können, müssen sie aber an der Scrollbar enden, nicht dahinter weitergehen.“
  - **Heute:** Die Ordnerleiste ist `ui.grip(scrollable(column![shared, accounts]))` (`folder_pane` in `crates/franko-app/src/ui/main_window.rs`). Iceds `scrollable` legt die Leiste ohne `spacing` **schwebend** über den Inhalt; der Inhalt bekommt die volle Breite. `scroll_grip` zeichnet den Griff 6 px breit mittig in den rechten 10 px (`track`), also 2 px vor dem rechten Rand. Gemessen im Headless-Bild: Ordnerzeilen (Auswahlfläche, Zielrahmen, Hover) reichen bis 236 px, der Griff liegt bei 228–234 px darüber – die Zeilen laufen unter ihm durch und schauen rechts 2 px heraus. Zu lange Zeilen (tief verschachtelt, lange Namen, schmale Leiste) zeichnet Iced weiter bis zum Rand des `scrollable`, auch unter der Leiste: `scrollable` beschneidet auf seine ganze Fläche, nicht auf die Inhaltsbreite. Ordnernamen werden nicht gekürzt (`ui.text(label, …)` in der Ordnerzeile).
  - **Umsetzung (Vorschlag):**
    1. Leiste **einbetten** statt schweben lassen: `scrollable(…).spacing(ui.gap(1))` (Iced 0.14: „embedded scrollbar … will take layout space, and will not float over the contents“). Iced zieht dann Leistenbreite (10 px) plus Abstand vom Inhalt ab – nur solange etwas zu scrollen ist; ohne Bildlauf bleibt die volle Breite. Die eigene Griff-Zeichnung in `scroll_grip` (rechte 10 px) passt dazu, `track` und Iceds Reserve müssen dieselbe Breite haben (`WIDTH` = `Scrollbar::default().width`).
    2. Inhalt an der Leiste **beschneiden**: die Spalte in `container(…).width(Length::Fill).clip(true)` legen, damit auch Zeilen, die nicht schmaler werden können, an der Leiste enden statt darunter weiterzulaufen.
    3. Ordnernamen kürzen statt überlaufen lassen: Beschriftung in `clipped(…)` (wie in anderen Zeilen), damit Zähler und Ebenen-Symbol rechts sichtbar bleiben.
  - **Gleiches Muster anderswo (beim Umsetzen mitprüfen, nicht still mitändern):** Alle `ui.grip(scrollable(…))` schweben. Die **Mailliste** (`virtual_list`) hat volle Zeilenbreite – die Auswahlfläche läuft dort ebenso unter der Leiste durch; beim Einbetten müsste der Spaltenkopf der einzeiligen Liste denselben Rand bekommen, sonst verrutschen die Spalten. Navigation der Einstellungen (`settings_window.rs`, Innenabstand `gap(2)`) liegt knapp an der Grenze; Mail-Ansicht, Konversation, Über Franko und Konto-/Passwortfenster haben genug Innenabstand.
  - **Test (zuerst):** Headless-Bild der Ordnerleiste mit so vielen Ordnern, dass sie scrollt: rechter Rand jeder Zeile (Auswahl-/Zielfläche) liegt links vom Griff, kein Pixel der Fläche rechts vom Griff; dazu ein Ordner mit sehr langem Namen bei schmaler Leiste – Name gekürzt, Zähler sichtbar, nichts rechts vom Griff. Ohne Bildlauf (wenige Ordner) bleibt die Zeile so breit wie heute.

- **Umgesetzt:** Knopfstil `style::folder_item` (Ziel in jedem Zustand, Hülle und `style::drop_target` entfallen) für Ordner, Rollen, „Gemeinsam“ und Kontonamen. Ordnerleiste mit `Scrollable::spacing(gap(0))`, Inhalt in `container(…).clip(true)`, Namen einzeilig in `clipped(…)`. Iced 0.14 kennt keine Auslassungspunkte: Zu lange Namen enden hart (wie Listenzeilen und Mailkopf). Tests: Drop-Test mit Zeiger (Ordner, gewählter Ordner, Kontoname, dunkel), `folder_pane_rows_end_before_the_scrollbar`. **Offen:** Mailliste (`virtual_list`) hat dasselbe Muster (Auswahlfläche unter der Leiste), nicht geändert.

## B9 – Eigene Verschiebe-Knöpfe auch im Mail-Fenster

- [x] **Tim:** „Im Lesefenster (eigenes Fenster) muss auch die Sonderaktionsleiste sein.“ (21.12.2026)
- **Annahme (beim Umsetzen kurz bestätigen):** „Sonderaktionsleiste“ = die eigenen Verschiebe-Knöpfe aus **Einstellungen → Aktionsleiste**, also die Leiste des Hauptfensters mit diesen Knöpfen. Offen: ob **Antworten**, **Allen antworten** und **Weiterleiten** ebenfalls als Knöpfe in die Fensterleiste sollen (im Hauptfenster stehen sie vorn).
- **Heute:** `main_window::window_bar` (`crates/franko-app/src/ui/main_window.rs`, „Aktionsleiste eines Mail-Fensters“) baut eine feste Reihe: Archivieren, Spam/Kein Spam, Löschen, Gelesen umschalten, Markieren – ohne eigene Knöpfe, ohne Antworten-Knöpfe (nur per Kürzel), ohne Trenner und ohne „…“-Menü. `window_command` (`crates/franko-app/src/app/actions.rs`) kennt die `move_button`-Befehle nicht: **Alt+1…9 tun im Mail-Fenster nichts**. `ActionMsg::Button(index)` wirkt fest auf die Listenauswahl (`self.list.selection()`, `Origin::List`), `button_state` prüft die Konten der Listenauswahl. Die Hilfe verspricht mehr: `lesen/mails-lesen.md` („Im eigenen Fenster lesen“) sagt „dieselben Aktionen wie im Hauptfenster“, `ordnen/aktionen.md` zählt die Fensterleiste ohne eigene Knöpfe auf.
- **Umsetzung (Vorschlag):**
  1. `tools()` für beide Fenster nutzbar machen: ein Ziel-Parameter (Listenauswahl oder Mail `id` im Fenster `window`) entscheidet, ob ein Knopf `Run(verb)` oder `RunOn(verb, vec![id], Origin::Window(window))` schickt; Antworten mit `Pane::Window(window)`. `window_bar` baut daraus dieselbe Leiste wie das Hauptfenster: Trenner, Beschriftungen, Überlauf ins „…“-Menü (Fenster ab 520 px breit).
  2. `ActionMsg::Button` bekommt das Ziel (z. B. `Button(index, Origin)` plus Mail-IDs). Bei `Origin::Window` wirkt der Knopf auf die Mail im Fenster; die vorhandene Logik in `execute` blättert danach weiter oder schließt das Fenster, wenn die Mail ihren Ordner verlässt.
  3. `button_state` nimmt die Konten als Parameter; im Fenster das Konto der angezeigten Mail (`folder_account` zu `summary.folder`). Knopf mit Ordner eines anderen Kontos: ausgegraut, Tooltip wie im Hauptfenster.
  4. `window_command`: `move_button()`-Befehle wie im Hauptfenster auf die sichtbaren Knöpfe abbilden (`settings.toolbar.visible().nth(n)`).
- **Test (zuerst):** in `crates/franko-app/tests/actions.rs`: Mail-Fenster öffnen, eigener Knopf (Rolle Archiv) steht in der Fensterleiste; Klick verschiebt die Mail des Fensters, nicht die Listenauswahl, und das Fenster rückt weiter; Alt+1 im Fenster ebenso; Knopf mit Ordner eines anderen Kontos ist im Fenster ausgegraut. `tests/english.rs`: Mail-Fenster mit eigenem Knopf zeichnen. Hilfe de/en: `ordnen/aktionen.md` (Leiste des Mail-Fensters), `ordnen/verschiebe-knoepfe.md` (Knöpfe auch im Mail-Fenster), ggf. `lesen/mails-lesen.md`; Screenshot des Mail-Fensters, falls die Hilfe eines zeigt.
- **Umgesetzt** mit der vollen Leiste des Hauptfensters, Antworten-Gruppe inklusive (Annahme, von Tim noch nicht ausdrücklich bestätigt). `tools()` nimmt ein Ziel (`Target::List`/`Target::Window`), `window_bar` nutzt dieselbe Knopfliste und Überlauf-Logik (`place_tools`), „…“ mit „Endgültig löschen“, Zustand `MailWindow::{width, overflow}`, `ActionMsg::{ButtonOn, WindowOverflow}`, `button_state_for` mit dem Konto der Mail im Fenster, Alt+1…9 in `window_command`, Esc schließt zuerst das „…“. Test `mail_window_has_the_move_buttons`.

## B10 – Rechtschreibung unter Linux: sagen, was zu installieren ist

- [x] **Tim:** „Auf meinem Arch meldet das Mail-Schreiben: kein Wörterbuch installiert. Wir verwenden ja System wörterbücher. Wenn das auf Linux überhaupt geht, dann wäre es gut, wenn es für gängige Systeme: Ubuntu, debian, arch, fedora hinweise gäbe, was zu installieren ist... Sprache müsste man im Entwurfsfenster dann auch umstellen können...“ (21.12.2026)
- **Ursache:** Die Meldung stimmt – auf Tims System ist `libhunspell` da, aber weder `hunspell-de` noch `hunspell-en_us` (`/usr/share/hunspell` fehlt). Die Hilfe nannte die Pakete, die App verwies nur auf die Hilfe. Die Sprachauswahl im Verfassen-Fenster (mit **Nicht prüfen**) gibt es seit M11, sie erscheint aber nur, wenn mindestens ein Wörterbuch gefunden wurde, und gesucht wurde nur beim Start (nach dem Installieren war ein Neustart nötig).
- [x] **Umgesetzt:** `franko_spell::setup` erkennt die Paketfamilie aus `/etc/os-release` (`ID`, `ID_LIKE`: Arch, Debian/Ubuntu, Fedora/RHEL samt Ablegern) und baut den Befehl für Deutsch und Englisch; `franko_spell::missing()` unterscheidet fehlende `libhunspell` von fehlenden Wörterbüchern. **Einstellungen → Schreiben → Rechtschreibprüfung** zeigt gefundene Wörterbücher oder den Befehl mit **Befehl kopieren** und **Erneut suchen** (lädt die Prüfung ohne Neustart neu, offene Verfassen-Fenster bekommen ihre Sprache); unbekannte Systeme bekommen den Verweis auf die Hilfe. Im Verfassen-Fenster steht neben „Kein Wörterbuch installiert – Prüfung aus“ der Link **Einrichten**. Hilfe de/en (`schreiben/rechtschreibung.md` mit Befehlstabelle inkl. openSUSE, `hilfe/fehlerbehebung.md`, `referenz/einstellungen.md`). Tests: `setup::tests` (Erkennung, Befehle), `missing_dictionaries_show_the_install_command_and_rescan`, `tests/english.rs` (drei Zustände der Seite).

## B11 – Text in der Mail-Ansicht markieren und kopieren

- [x] **Tim:** „in der mail ansicht muss ich markieren und text kopieren können“ (21.12.2026)
- **Heute:** In der Mail-Ansicht lässt sich nichts markieren – weder in der HTML- noch in der Textfassung, auch nicht Kopf, Details oder Quelltext.
  - **Textfassung:** Jeder Absatz ist ein eigenes `LinkText` (`crates/franko-app/src/ui/link_text.rs`, gebaut in `text_blocks` in `mail_view.rs`). Es zeichnet Text, Links und Suchtreffer, kennt aber nur Klick und Überfahren von Links. Dasselbe gilt für eingebettete Mails und den Verlauf einer Konversation.
  - **Kopf, Details, Quelltext:** Iced-`text` (Betreff über `ui.marked`, Absender, Adresse, Empfängerzeile, Kopfzeilen, Rohmail). Iced 0.14 kann in `text` nicht markieren.
  - **HTML-Fassung:** Kacheln (Bilder) aus dem Render-Thread (`html_view.rs`, `franko-html`); das Widget meldet nur Zeiger und Klick. So entschieden in M05 („Offene Punkte“: nicht markierbar, Hinweis in der Hilfe).
  - **Die Hilfe stimmt nicht:** `lesen/mails-lesen.md` (de/en) rät „Zum Kopieren **Als Text anzeigen** wählen“ – dort geht es ebenso wenig. Deshalb Bug statt Wunsch.
- **Was es gibt:**
  - Iceds `text_editor` (schreibgeschützt) könnte markieren, verliert aber Zitatbalken, Ebenenfarben je Block, Links und Treffer – für den Mailtext ungeeignet.
  - Iceds `Paragraph` gibt den cosmic-text-Buffer heraus: Treffer (`hit`) und Markierungsflächen je Zeile (`layout_runs` + `highlight`). Genau so markiert und kopiert der Spike `spikes/wysiwyg` über Blöcke hinweg (ADR 0021).
  - Blitz 0.3.0-beta.7 (unser Stand) markiert selbst: `find_text_position`, `set_text_selection`, `extend_text_selection_to_point`, `get_selected_text`, `get_text_selection_ranges`; `blitz-paint` zeichnet die Hervorhebung. Kein Blitz-Update nötig.
- **Umsetzung (Vorschlag):**
  1. **Textfassung:** Neues Widget `MailText` statt `text_blocks`: alle Blöcke eines Textes in einem Widget, je Block ein gecachter `Paragraph`, Zitatbalken, Ebenenfarben, Links und Suchtreffer wie heute. Die Auswahl (Block und Byte-Versatz für Anker und Fokus, an Zeichengrenzen) liegt im Widget-Zustand: Ziehen markiert, auch über Absätze hinweg; Doppelklick wählt ein Wort, Dreifachklick einen Absatz; Umschalt+Klick erweitert. Ein Link öffnet sich weiter per Klick, nur nicht, wenn man auf ihm zu ziehen beginnt. Hervorhebung in der Auswahlfarbe (Token `selection`) hinter dem Text. Gilt für Vorschau, Mail-Fenster, eingebettete Mails und den Verlauf.
  2. **Kopf, Details, Quelltext:** dasselbe Widget ohne Links, ein Block je Text – Betreff, Absender und Adresse, Empfänger- und Datumszeile, Kopfzeilen, Rohmail. Im Verlauf bleibt der Kopf einer Mail Klickfläche zum Auf- und Zuklappen; markierbar ist dort der Text der aufgeklappten Mail.
  3. **HTML-Fassung:** neue Anfragen an den Render-Thread (Auswahl beginnen, erweitern, Wort wählen, aufheben, Text holen). Antwort: die betroffenen Kacheln, neu gezeichnet mit Blitz' Hervorhebung. Beim Ziehen nur die jeweils letzte Zeigerposition rendern (Ereignisse zusammenfassen), damit es flüssig bleibt. Blitz verbindet Absätze beim Auslesen mit einem Leerzeichen; der Adapter setzt den Text selbst aus `get_text_selection_ranges` zusammen (Blockgrenze → Zeilenumbruch). Der Hinweis in der Hilfe entfällt.
  4. **Kopieren:** **Strg+C** (macOS **Cmd+C**) kopiert die Markierung als reinen Text. Das Widget verbraucht die Taste nur bei aktiver Markierung, sonst bleibt alles wie heute (`key_event` in `app.rs` sieht nur nicht verbrauchte Tasten). Rechtsklick auf die Markierung: Menü **Kopieren**. Ein Klick anderswo hebt die Markierung auf. Zwischenablage über Iceds `clipboard::write` (reicht für Text); unter Linux zusätzlich die Primärauswahl (Einfügen mit der mittleren Maustaste).
- **Offen (beim Umsetzen klären):**
  - **Strg+A** wählt heute alle Mails der Liste. Vorschlag: Nach einem Klick in den Mailtext wählt Strg+A den ganzen Text dieser Mail, nach einem Klick in die Liste wieder alle Mails.
  - **Zitate beim Kopieren** mit „> “ je Ebene oder als reiner Text? Vorschlag: reiner Text, wie er dasteht.
  - **Reihenfolge:** Textfassung und Kopf zuerst (klein, ohne Render-Thread), HTML als zweiter Schritt – oder beides zusammen.
  - **Branch:** eigener Branch von `main` (z. B. `backlog-b11`), damit es mit einer 0.9.x kommen kann und nicht auf M16 wartet.
- **Beziehung zu M16:** Der WYSIWYG-Editor braucht dieselben Teile (Treffer, Markierungsflächen, Wort- und Absatzgrenzen, Kopieren). Diese in ein gemeinsames Modul neben dem Iced-Interna-Modul aus ADR 0021 legen, damit der Editor sie später mitnutzt.
- **Test (zuerst):** Unit für die Auswahl-Logik (Anker/Fokus über Blöcke → Text mit Zeilenumbrüchen, rückwärts markiert, Wortgrenzen, Umlaute und Emoji an Zeichengrenzen). Headless (`iced_test`): in der Vorschau vom ersten in den zweiten Absatz ziehen, Strg+C → kopierter Text stimmt; Klick auf einen Link ohne Ziehen öffnet ihn; Strg+C ohne Markierung ändert nichts; Klick anderswo hebt auf. HTML: Engine-Test in `franko-html/tests/engine.rs` (Punkt → Auswahl → Text mit Zeilenumbruch zwischen Absätzen) und Headless-Bild mit Hervorhebung. `tests/english.rs`: Menü **Copy**. Hilfe de/en: `lesen/mails-lesen.md` (Abschnitt „Text markieren und kopieren“ statt Hinweis), `referenz/tastenkuerzel.md` (Strg+C), `HILFE-ANNAHMEN.md`; M05 „Offene Punkte“ mit Verweis auf B11.
- **Umgesetzt** (Tim: „Alles jetzt umsetzen“): alles in einem Schritt auf `backlog-b11`, abgezweigt von `backlog-0.9.3` statt `main`, weil `main` B8–B10 noch nicht hat. Strg+A und Zitate wie vorgeschlagen.
  - **Logik:** `franko_core::selection` (Stellen, Auswahl über Blöcke, Wort- und Absatzgrenzen an Zeichengrenzen) – auch für M16 nutzbar.
  - **Text, Kopf, Details, Quelltext:** Widget `ui/mail_text.rs` statt `link_text.rs`, für Mailtext, eingebettete Mails, Verlauf, Betreff, Absender, Empfänger- und Datumszeile, Kopfzeilen und Rohmail. Im Verlauf bleibt der Kopf einer Mail Klickfläche zum Auf- und Zuklappen.
  - **HTML:** `HtmlRenderer::select` mit `franko_html::Select`; der Render-Thread markiert im Blitz-Dokument und meldet Text und betroffene Höhe. Die App schickt beim Ziehen nur die jeweils letzte Stelle hinterher und zeichnet nur die betroffenen Kacheln neu. Fern von jedem Text (große Lücke, unter dem Dokument) rastet die Auswahl am nächsten Absatz ein; Blöcke nur mit einem Bild zählen nicht, mit ihnen liefert Blitz keine Auswahl. Die Markierung hat Blitz' feste Farbe (hellblau), nicht das Token `selection` – auf dem weißen „Papier“ passt das.
  - **Kopieren:** `Message::Copy` (Zwischenablage, schließt das Menü), `Message::CopyPrimary` (nur Linux), `Message::TextMenu` (Menü **Kopieren**, schließt bei jeder Taste).
  - **Tests:** `franko-core` `selection` (7), `franko-html/tests/engine.rs` (Ziehen über Absätze mit Neuzeichnen nur dort, Wort/Absatz/Alles/Aufheben, Einrasten fern vom Text, Bild unter dem Text, Render-Thread), `tests/reading.rs` (`mail_text_selects_and_copies`, `quoted_text_copies_plain_and_context_menu`), `tests/html.rs` (`html_text_selection` mit Hervorhebung in der Kachel, `html_view_reports_selection_gestures`), `tests/english.rs` (Menü **Copy**).

## B12 – Formatierung mitten im Wort

- [x] **Tim:** „wenn teile eines wortes markiert sind, funktioniert bold/kursiv usw. nicht“ (21.12.2026, Bildschirmfoto: „sfsdfds“, Mitte markiert, **B** aktiv, Text normal)
- **Ursache:** Modell und Leiste stimmen – nach **B** hat der Block die Läufe `s` / **`fsd`** / `fds`. Falsch ist nur die Darstellung: cosmic-text 0.15.0 (über Iced 0.14) setzt reine ASCII-Wörter in einem Lauf mit der Schrift ihres ersten Zeichens. Mitten im Wort fett bleibt so unsichtbar, fetter Wortanfang macht das ganze Wort fett; Wörter mit Umlaut waren nicht betroffen. Upstream ab cosmic-text 0.16 behoben, für 0.15 gibt es keinen Fix, Iced 0.14 ist aktuell.
- **Umgesetzt:** cosmic-text 0.15.0 als Kopie mit dem Upstream-Fix unter `vendor/cosmic-text`, per `[patch.crates-io]` (ADR 0022, Optionen dort). Wirkt auf alle Iced-Texte, nicht nur den Editor.
- **Test (zuerst, rot ohne Fix):** `bold_inside_a_word_is_drawn_bold_only_there` in `crates/franko-app/src/ui/rich_editor/tests.rs` – Breite von „sfsdfds“ normal < fett an Anfang, Mitte, Ende < ganz fett; dazu „Größe“ mit fettem Anfang.

## F5 – Gemeinsame Ansicht unter „Allgemein“, je Konto nur „gehört dazu“

- [x] **Tim:** „Unter Allgemein gibt es eine Einstellung, um die gemeinsamen Ansichten überhaupt zu steuern. In den Sonderordnern steuern wir, welches Konto was beisteuert. Wenn die Ansicht gar nicht an ist, weisen wir dort mit einem Link in die richtige Einstellungsseite darauf hin. Da es keinen Sinn macht, dass ein Konto im gemeinsamen Posteingang drin ist, in Gesendet aber nicht, nehmen wir die Auswahl, was es überhaupt gibt, mit in Allgemein. Im Konto dann nur noch ‚Teil der gemeinsamen Ansicht‘, mit besserem Wording.“ (21.12.2026; Anlass: Tim hat den Schalter für den gemeinsamen Posteingang nicht gefunden.)
- **Heute:**
  - Die Auswahl steht auf der Seite **Sonderordner** jedes Kontos im Abschnitt **GEMEINSAME ANSICHT** (`roles_page.rs`, `view`, Konstante `SHARED`): Haken für Posteingang und die sechs Sonderrollen. Sie gilt aber für alle Konten (`Settings::shared`, `[shared] inbox` und `[shared] roles` in `franko-core/src/settings.rs`). Man sucht sie also bei einem einzelnen Konto, obwohl sie global ist; unter **Allgemein** (`system_pages::general`) gibt es nur Infobereich und Updates.
  - Ein Konto lässt sich nicht herausnehmen: Gemeinsame Ansichten fassen immer alle Konten zusammen (`role_folders(None, …)` in `app/roles.rs`, Zähler `role_unseen` in `main_window.rs`). „Gemeinsam“ erscheint ab zwei Konten (`Shared::MIN_ACCOUNTS`, `Franko::shared_view` in `app.rs`).
  - Beim Abschalten wechselt die Liste zur Startansicht (`ensure_source`, `home_source`: gemeinsamer Posteingang, sonst Posteingang des ersten Kontos).
- **Umsetzung (Vorschlag):**
  1. **Allgemein**, neuer Abschnitt **GEMEINSAME ANSICHT** vor **INFOBEREICH**:
     - Haken **Ordner aller Konten oben unter „Gemeinsam“ zusammenfassen** (an).
     - Darunter, eingerückt und bei „aus“ ausgegraut, die Ordner von heute: **Posteingang**, **Entwürfe**, **Gesendet**, **Archiv**, **Spam**, **Papierkorb** (Vorgabe Posteingang, Gesendet, Entwürfe).
     - Hinweis: „Erscheint ab zwei Konten. Ob ein Konto dazugehört, legst du bei seinen Sonderordnern fest.“
  2. **Sonderordner** eines Kontos, Abschnitt **GEMEINSAME ANSICHT** nur noch mit einem Haken: **Mails dieses Kontos auch unter „Gemeinsam“ zeigen** (an). Darunter „Welche Ordner unter „Gemeinsam“ stehen, legst du unter **Allgemein** fest.“ mit **Allgemein** als Link.
     - Ist die Ansicht aus (Haken unter **Allgemein** aus oder kein Ordner gewählt), bleibt der Haken sichtbar, aber ausgegraut, und darunter steht „Die gemeinsame Ansicht ist ausgeschaltet.“ mit dem Link **Unter Allgemein einschalten**. Beide Links öffnen die Seite **Allgemein** (`Message::SettingsPage(Page::General)`).
  3. **Daten:** `[shared] enabled` (Vorgabe an) neben `inbox` und `roles`, die bleiben, wo sie sind. Je Konto `in-shared` (Vorgabe an). Ältere Dateien verhalten sich wie heute.
  4. **Logik:** „Gemeinsam“ erscheint, wenn die Ansicht an ist, mindestens ein Ordner gewählt ist und mindestens zwei Konten dazugehören (`MIN_ACCOUNTS` zählt nur noch diese). Gemeinsame Ansichten, ihre Zähler und eigene Antworten im Verlauf nehmen nur die Ordner dieser Konten (eigener Helfer statt `role_folders(None, …)`). Ändert sich etwas, greift wie heute `ensure_source`.
  5. **Unverändert:** Die Zahl im Symbol des Infobereichs zählt weiter die Posteingänge **aller** Konten, auch wenn die Ansicht aus ist oder ein Konto nicht dazugehört. In Hilfe und Konzept heißt es dann „ungelesene Mails in den Posteingängen aller Konten“ statt „im gemeinsamen Posteingang“. Die Suche **Alle Konten** und der Postausgang bleiben wie sie sind.
- **Offen (beim Umsetzen klären):**
  - **Eigener Hauptschalter** wie oben, oder nur die Ordner-Haken (nichts angehakt = aus)? Vorschlag: Hauptschalter. Dann bleibt die Auswahl beim Aus- und wieder Einschalten erhalten, und „aus“ ist ein klarer Zustand für den Hinweis auf der Kontoseite.
  - **Wortlaut** der beiden Haken. Alternativen für das Konto: „Teil der gemeinsamen Ansicht“, „Unter „Gemeinsam“ mitzeigen“.
  - **Branch:** eigener Branch von `main` (z. B. `backlog-f5`).
- **Konzept:** Abschnitt Ordnerleiste („Gemeinsam … ist wählbar“) und Infobereich nachziehen. Kein ADR nötig, es ist eine kleine Ergänzung wie F1.
- **Test (zuerst):** `franko-core` `settings`: ältere Datei → `enabled` und `in-shared` an, Hin und zurück. Headless (`tests/roles.rs`): drei Konten, eins nimmt nicht teil → seine Mails fehlen im gemeinsamen Posteingang und im Zähler; nimmt nur noch ein Konto teil, verschwindet „Gemeinsam“ und die Liste springt zum Posteingang des ersten Kontos; Hauptschalter aus → Abschnitt weg, Auswahl bleibt. Seiten: **Allgemein** zeigt den Abschnitt; **Sonderordner** zeigt den Haken, bei ausgeschalteter Ansicht den Hinweis, und der Link sendet `SettingsPage(Page::General)`. `tests/english.rs`: neue Texte.
- **Hilfe (de/en):** `ordnen/sonderordner.md` (Abschnitt „Der gemeinsame Posteingang“), `referenz/einstellungen.md` (**Allgemein**, **Sonderordner**, Infobereich-Satz), `referenz/glossar.md`, `erste-schritte/oberflaeche.md` prüfen; `HILFE-ANNAHMEN.md` (Zeile Sonderordner-Seite, `settings.toml`-Schlüssel); Bilder `einstellungen-sonderordner` und der Seite **Allgemein** neu. Neue Texte in den englischen Katalog, Changelog.
- **Umgesetzt** (Tim: „jetzt umsetzen, mit Hauptschalter“) auf `backlog-f5`:
  - **Modell:** `[shared] enabled` (`Shared::active`), je Konto `in-shared` (`Account::in_shared`), `Settings::shared_members` und `shared_shown` statt `Shared::shown(accounts)`.
  - **Logik:** `shared_folders` (nur beteiligte Konten) für gemeinsame Ansichten und eigene Antworten im Verlauf; `role_unseen` im Ordnerbaum ebenso. Der Verlauf beim Lesen nimmt Gesendet weiter aus allen Konten (`load_reader`), der Infobereich zählt alle Posteingänge. Nach jeder Änderung `shared_changed`: speichern, `ensure_source`, sonst Liste neu laden, wenn sich ihre Ordner ändern.
  - **Seiten:** `system_pages::shared_view` (Abschnitt auf **Allgemein**, gesperrte Haken über `check_maybe`), `roles_page` nur noch mit `IN_SHARED` und Link (`GENERAL_LINK` bzw. bei ausgeschalteter Ansicht `SHARED_OFF` und `TURN_ON`). Gesperrte, angehakte Kästchen sind grau statt in Akzentfarbe.
  - **Wortlaut** wie vorgeschlagen; Hinweis auf **Allgemein** statt eingebettetem Link: „Die Ordner dort sind für alle Konten dieselben.“ + **Ordner unter Allgemein wählen**.
  - **Tests:** `settings::tests::shared_view_has_a_switch_and_members`, `tests/roles.rs` (`shared_view_switch_and_members` mit drei Konten, `settings_page_shows_and_changes_roles` mit beiden Seiten und Link), `tests/english.rs` (Bild „Gemeinsam aus“).

## F6 – Kontoname nachträglich ändern

- [x] **Tim:** „Kontoname nachträglich änderbar machen. In den Einstellungen einfach mit Stift-Icon oder so.“ (21.12.2026)
- **Heute:**
  - Der Name (`Account::display_name`) entsteht im Assistenten (`wizard.rs`, `finish`: eingegebener Name, sonst die Adresse). **Server ändern …** öffnet den Assistenten erneut, übernimmt aber alles außer den Servern unverändert (`..(**existing).clone()`), der Name bleibt also fest.
  - Auf der Seite **Konto** steht er nur als Überschrift (`settings_window.rs`, `Page::Account`: `ui.text(account.display_name …)`), ohne Bearbeiten.
  - **Die Hilfe stimmt nicht:** `erste-schritte/konto-einrichten.md` („dazu kommt der Anzeigename“) und `referenz/einstellungen.md` („**Anzeigename** und **Kontofarbe**“) tun so, als ließe er sich dort ändern.
  - Der Name erscheint außerdem in der Navigation der Einstellungen, im Ordnerbaum, im Titel der Seite **Sonderordner**, auf der Seite **Aktionsleiste**, in der Statusleiste, in Meldungen („… in einem anderen Konto“), in der Absenderauswahl und als Beschriftung der Einträge im Schlüsselbund (`access.rs`, `wizard.rs`; gesucht wird dort nach Konto-ID, nicht nach Name).
- **Umsetzung (Vorschlag):**
  1. Seite **Konto**: neben der Überschrift ein kleiner Stift-Knopf (Lucide `pencil`, neu unter `assets/icons/`, ISC wie die übrigen) mit Tooltip **Umbenennen**. Ein Klick macht die Überschrift zum Eingabefeld mit dem Namen, markiert und mit Fokus. **Enter** oder ✓ übernimmt, **Esc** oder ✕ verwirft. Leer oder nur Leerzeichen lässt sich nicht übernehmen.
  2. Übernehmen speichert sofort (`settings.toml`); alle Stellen oben lesen den Namen aus den Einstellungen und zeigen ihn ohne Neustart. Kein Rückgängig nötig: Umbenennen ist selbst umkehrbar.
  3. **Schlüsselbund:** Die Beschriftung der gespeicherten Einträge bleibt beim alten Namen; gefunden werden sie über die Konto-ID, es geht also nichts verloren. Vorschlag: so lassen (die Beschriftung sieht man nur in der Schlüsselbund-Verwaltung des Systems).
- **Offen (beim Umsetzen klären):** Auch im Ordnerbaum per Rechtsklick auf das Konto (**Umbenennen …**)? Vorschlag: nein, nur in den Einstellungen, wie gewünscht. Schlüsselbund-Beschriftung mitziehen?
- **Test (zuerst):** Headless: Stift → Feld mit dem Namen; Text ändern, Enter → `display_name` geändert, gespeichert, Navigation und Ordnerbaum zeigen den neuen Namen; Esc verwirft; leerer Name lässt sich nicht übernehmen. `tests/english.rs`: Tooltip **Rename** und das Feld.
- **Hilfe (de/en):** `erste-schritte/konto-einrichten.md` (Abschnitt Kontofarbe und Name), `referenz/einstellungen.md` (Seite **Konto**), `HILFE-ANNAHMEN.md`. Neue Texte in den englischen Katalog, Changelog.
- **Umgesetzt** (Tim: „gleich mit“) auf `backlog-f5`, zusammen mit F5:
  - Stift ist das vorhandene Lucide-Symbol `square-pen` (kein neues Icon nötig). `system_pages::account_name`: Überschrift mit Stift (`RENAME_BUTTON`), sonst Feld `RENAME_INPUT` mit ✓/✕; Zustand `Franko::rename`, Nachrichten `SystemMsg::RenameStart`/`RenameInput`/`RenameSave`/`RenameCancel`. Esc im Einstellungsfenster und ein Seitenwechsel verwerfen.
  - Nur in den Einstellungen, kein Eintrag im Kontextmenü; die Beschriftung im Schlüsselbund bleibt beim alten Namen (wie vorgeschlagen).
  - **Tests:** `tests/settings_window.rs` (`account_name_is_renamed_with_the_pencil`), `tests/english.rs` (Bild „Konto umbenennen“).

## B13 – Zahl in der Taskleiste zählt hoch

- [x] **Tim:** „Die Nummer im Taskleisten-Overlay zählt dauerhaft hoch. Erste Mail: 1, Mail gelesen, Overlay weg. Nächste Mail: 2.“ (23.12.2026)
- **Ursache:** Die Zahl kam nicht von Franko, sondern vom Desktop, der liegen gebliebene Benachrichtigungen zählt. Franko nahm sie nach dem Lesen nicht zurück.
- **Umgesetzt:** Gelesene Mails nehmen ihre Benachrichtigung zurück; unter Linux meldet Franko die Zahl der ungelesenen Mails selbst (`com.canonical.Unity.LauncherEntry`). Tests in `tests/desktop.rs`.

## F10 – Eigene Google-Client-ID

- [ ] **Tim (28.12.2026):** „Langfristig sollten wir eine Google Client ID holen.“
- **Heute:** OAuth2 ist eingebaut (ADR 0016), Franko bringt aber keine Registrierung mit. Gmail geht mit App-Passwort (F7).
- **Vorher zu klären:** Registrierung im Google-Konto des Maintainers; Google prüft Apps mit vollem Mailzugriff (`https://mail.google.com/`) zusätzlich, Aufwand und Kosten der Prüfung aktuell nachsehen; wie die Client-ID in ein quelloffenes Programm kommt. Danach ADR, Datenschutzerklärung und Hilfe nachziehen. Microsoft ist derselbe Weg.

## B14 – Gmail zeigt nur „[Gmail]“

- [x] **Tim (29.12.2026):** „Ich sehe für mein GMail Konto einen Ordner [GMail]. Aber die richtigen Ordner nicht.“
- **Ursache:** Gmail meldet nur `INBOX` und den nicht wählbaren Behälter `[Gmail]` als abonniert; Franko zeigte und synchronisierte nur Abonniertes. Sonderordner ohne Abo standen als Rolle in der Leiste, blieben aber leer.
- **Umgesetzt:** Bei `X-GM-EXT-1` gelten alle Ordner als abonniert, Abonnieren/Abbestellen entfällt im Menü. Sonderordner gleicht Franko immer ab (`FolderInfo::auto_sync`). „Alle Nachrichten“, „Markiert“, „Wichtig“ und nicht abonnierte Ordner lädt es beim Öffnen. Die Kontoseite weist auf nicht abonnierte Ordner hin (**Alle abonnieren**).

## F11 – Senden und empfangen

- [x] **Tim (29.12.2026):** „Ein Knopf, um einen Ordner direkt zu aktualisieren, aka senden/empfangen“, als Symbol neben der Zahl der Nachrichten.
- **Umgesetzt:** `EngineCommand::SyncFolder`, Befehl `Refresh` (F5), Symbol im Listenkopf, Eintrag im Menü von Ordner und Konto. Wartendes im Postausgang geht sofort erneut hinaus; geplante und endgültig abgelehnte Mails nicht.
