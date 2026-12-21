# 0022 – Gepatchtes cosmic-text 0.15 für Stilwechsel im Wort

- **Status:** angenommen (Tim, 21.12.2026: „funktioniert, merge in main“; in 0.10.0)
- **Datum:** 2026-12-21
- **Meilenstein:** Backlog B12 (nach M16)

## Kontext

Tim (B12): Im Modus *Formatiert* wirken fett, kursiv usw. nicht, wenn nur ein Teil eines Worts markiert ist.
Das Modell stimmt (Läufe `s` / **`fsd`** / `fds`, die Leiste zeigt **B** aktiv), aber der Editor zeichnet das
ganze Wort normal; ist der Wortanfang fett, wird umgekehrt das ganze Wort fett. Mit Umlaut im Wort tritt es
nicht auf.

Ursache ist cosmic-text 0.15.0, das Iced 0.14 (`iced_graphics`, Anforderung `0.15`) für alle Texte nutzt:
`ShapeWord::build` hat einen schnellen Weg für reine ASCII-Wörter, der das ganze Wort in einem Lauf mit den
Attributen seines ersten Zeichens setzt. Upstream ist das ab 0.16.0 behoben (Bedingung: alle Attribute im Wort
passen zum Anfang), eine 0.15.x mit dem Fix gibt es nicht. Iced 0.14.0 ist die neueste Version (Stand
21.12.2026), Franko pinnt sie bewusst.

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| **Kopie von cosmic-text 0.15.0 mit dem Upstream-Fix**, eingebunden per `[patch.crates-io]` (`vendor/cosmic-text`) | Behebt die Ursache für alle Iced-Texte; Änderung ist der unveränderte Upstream-Code (eine Bedingung); Iced bleibt gepinnt | Rund 400 KB Fremdcode im Repo; muss beim Iced-Upgrade wieder raus | MIT OR Apache-2.0 (unverändert) |
| Iced auf eine Version mit cosmic-text ≥ 0.16 heben | Kein Fremdcode | Gibt es nicht; Iced `master` wäre ein ungeprüfter Sprung mitten im Release-Zyklus | MIT |
| Umgehung im Editor-Widget: an Stilgrenzen im Wort ein unsichtbares Nicht-ASCII-Zeichen (U+2060) in den Paragraphen einfügen, damit cosmic-text den langsamen Weg nimmt | Keine Abhängigkeit geändert | Alle Byte-Stellen zwischen Modell und Darstellung umrechnen (Cursor, Treffer, Auswahl, Zeilen, Unterstreichung, Rechtschreibung, IME) – fehleranfällig; hilft nur dem Editor | – |
| Git-Abhängigkeit auf einen eigenen Fork | Wie Option 1 | Zusätzliches Repo pflegen; `cargo deny` muss eine Git-Quelle erlauben; Builds brauchen GitHub | wie Option 1 |

## Entscheidung

Kopie von cosmic-text 0.15.0 (crates.io) mit dem Fix aus cosmic-text `main` in `vendor/cosmic-text`, per
`[patch.crates-io]` statt der Registry-Version, bis Iced eine cosmic-text ≥ 0.16 mitbringt.

## Folgen

- `vendor/cosmic-text`: nur `src/`, Lizenzen, README und eine gekürzte `Cargo.toml` (ohne Tests, Benchmarks,
  Dev-Abhängigkeiten). Die Änderung steht in `vendor/cosmic-text/FRANKO.md` und ist im Code mit „Franko
  (ADR 0022)“ markiert. `vendor` ist aus dem Workspace ausgeschlossen (kein Clippy, keine Tests dafür).
- `Cargo.lock` führt cosmic-text ohne Registry-Quelle; `cargo deny check` bleibt grün (Lizenz unverändert),
  `cargo xtask licenses` nennt cosmic-text weiter mit MIT OR Apache-2.0.
- Test `bold_inside_a_word_is_drawn_bold_only_there` (`crates/franko-app/src/ui/rich_editor/tests.rs`) misst die
  Breite eines Worts mit fettem Anfang, Mitte und Ende; er fällt beim Iced-Upgrade auf, falls der Fix fehlt.
- Beim Iced-Upgrade: Ordner, Patch-Eintrag und `exclude = ["vendor"]` streichen, diese ADR als abgelöst
  markieren.
- Anwenderhilfe: keine Änderung, sie beschreibt das richtige Verhalten schon.
