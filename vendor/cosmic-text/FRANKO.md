# cosmic-text 0.15.0 mit Fix für Stilwechsel im Wort

Kopie von [cosmic-text](https://github.com/pop-os/cosmic-text) **0.15.0** von crates.io
(Git `c82ee1c5b5b8032e91eaff1cb34294b538727a7d`), eingebunden über `[patch.crates-io]` in der
`Cargo.toml` des Workspace. Lizenz unverändert MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`).
Begründung: [ADR 0022](../../docs/adr/0022-cosmic-text-patch.md), Backlog B12.

## Änderung

Nur `src/shape.rs`, `ShapeWord::build`: Der schnelle Weg für reine ASCII-Wörter setzte das ganze
Wort mit den Attributen seines ersten Zeichens. Fett oder kursiv mitten im Wort ging so verloren
(„s**fsd**fds“ blieb normal, „**sfs**dfds“ wurde ganz fett). Die Bedingung des schnellen Wegs ist aus
cosmic-text `main` übernommen: Er gilt nur noch, wenn alle Attribute im Wort zum Anfang passen.
Upstream ist das ab 0.16.0 behoben, die Prüfung auf Lücken zwischen den Spans kam nach 0.19.0
dazu (für Iced ohne Belang, dort deckt jeder Span seinen Text ab).

Weggelassen gegenüber dem Paket: `tests/`, `benches/`, `fonts/`, `sample/`, `screenshots/`,
Beispiele und Dev-Abhängigkeiten (in der `Cargo.toml` gestrichen).

## Wieder entfernen

Sobald Franko auf eine Iced-Version mit cosmic-text ≥ 0.16 (oder einer 0.15.x mit dem Fix)
wechselt: Ordner `vendor/cosmic-text`, den Eintrag unter `[patch.crates-io]` und
`exclude = ["vendor"]` streichen, ADR 0022 als abgelöst markieren. Der Test
`bold_inside_a_word_is_drawn_bold_only_there` in `crates/franko-app/src/ui/rich_editor/tests.rs`
prüft das Verhalten weiter.
