# 0008 – Rechtschreibprüfung: System-APIs und Hunspell unter Linux

- **Status:** umgesetzt mit Weg L2 (ohne MPL-Freigabe, M11); `spellbook` (L1) bleibt damit ungenutzt, eine MPL-2.0-Freigabe ist nicht nötig
- **Datum:** 2026-12-15
- **Meilenstein:** M01

## Kontext

Franko prüft mit der Rechtschreibprüfung bzw. den Wörterbüchern des Systems und liefert keine
Wörterbücher aus (Konzept, „Rechtschreibprüfung“). Windows und macOS haben eigene APIs, unter Linux
gibt es installierte Hunspell-Wörterbücher (`.aff`/`.dic`). Für Linux stehen zwei Wege zur Wahl:
`spellbook` (reines Rust, MPL-2.0) oder die System-`libhunspell`, zur Laufzeit geladen.

Spike: `spikes/spell` (`DICT=/pfad/de_DE cargo run --release -p spike-spell`). Gemessen mit dem
de_DE-Wörterbuch (igerman98/frami, UTF-8, 258.200 Einträge) und `libhunspell` 1.7.6 von Arch Linux.

## Messwerte (Linux, Ryzen 7 5800X)

| | `spellbook` 0.4.2 | `libhunspell` 1.7.6 über `libloading` |
| --- | --- | --- |
| Wörterbuch laden | 54 ms, +23 MiB | 60 ms, +16 MiB |
| Wort prüfen (19 Testwörter, Mittel) | 3,3 µs | 272 µs |
| Vorschläge für „Fehlr“ | 47,5 ms: Fehl, Fehler, Fehl-, Fehl r, Fehle, Fehlt | 21,4 ms: Fehl, Fehler, Fehl-, Fehle, Fehlt |
| Vorschläge für „Tipfehler“ | Tipphehler, Tippfehler, Topfehler, Typfehler | Typfehler, Tipphehler |
| Ergebnisse richtig/falsch | identisch bei allen 19 Wörtern (Komposita wie „Donaudampfschifffahrt“, „Bestellbestätigung“ erkannt; „Strasse“, „Fehlr“, „xqzt“ abgelehnt) | identisch |
| Was ausgeliefert wird | Rust-Code unter MPL-2.0 im Binary | nichts; Bibliothek muss installiert sein |
| `unsafe` in Franko | nein | ja (FFI) |

Windows (`ISpellChecker` über die `windows`-Crate) und macOS (`NSSpellChecker` über `objc2-app-kit`)
ließen sich auf dem Linux-Rechner des Spikes nicht ausführen. Beide APIs sind dokumentiert, liefern
Fehlerbereiche und Vorschläge und brauchen keine eigenen Wörterbücher; beide verlangen FFI-Aufrufe
(`unsafe`). Sie werden in der Schreiben-Phase auf den CI-Runnern geprüft.

## Optionen (Linux)

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| **L1: `spellbook`** | reines Rust, schnell, kein `unsafe`, keine Laufzeitabhängigkeit außer den Wörterbüchern | MPL-2.0 (Datei-Copyleft, nur Einzelfreigabe) | MPL-2.0 |
| L2: `libhunspell` zur Laufzeit (`libloading`) | nichts gebündelt; ausgereifte Referenz-Implementierung | Bibliothek oft nicht installiert (Firefox/Thunderbird bringen eigene mit); `unsafe`-FFI; beim Prüfen ~80× langsamer | ISC (`libloading`); Hunspell selbst wird nicht verteilt |
| L3: `hunspell-rs` (beim Bauen gelinkt) | einfache API | Abhängigkeit des Pakets von `libhunspell`, Build braucht Header; LGPL/MPL/GPL-Bibliothek fest gelinkt | MIT + System-Lib |

## Entscheidungsvorlage

Empfehlung: **L1 `spellbook`**, sobald der Maintainer MPL-2.0 für diese eine Crate freigibt. Begründung:
gleiche Ergebnisse wie Hunspell, schneller, kein `unsafe`, keine zusätzliche Systembibliothek. Die
MPL-Pflichten (Quelltext der MPL-Dateien verfügbar halten, Lizenztext mitliefern) erfüllen der
Verweis auf crates.io und die Lizenzliste im About-Dialog; Franko verändert die Dateien nicht.

Ohne Freigabe: **L2** – `libhunspell` zur Laufzeit laden; fehlt sie, bleibt die Prüfung aus, und die
Sprachauswahl sagt das.

Bis zur Entscheidung bleibt `deny.toml` unverändert (MPL-2.0 nicht erlaubt).

## Folgen (für beide Wege)

- `franko-spell` kapselt die Plattformen hinter einem Trait (`check(text, lang) -> Vec<Range>`,
  `suggest(word, lang)`, `add_to_user_dictionary`). Das Benutzerwörterbuch gehört Franko.
- Die Windows- und macOS-Anbindung braucht FFI. **Abweichung von `unsafe_code = "deny"`:** Nur
  `franko-spell` darf `unsafe` in den Plattformmodulen nutzen, jede Stelle mit `// SAFETY:`-Kommentar.
- Wörterbuchsuche unter Linux: `DICPATH`, `~/.local/share/hunspell`, `/usr/share/hunspell`,
  `/usr/share/myspell/dicts`, `/usr/local/share/hunspell`; die Anwenderhilfe nennt Pakete wie
  `hunspell-de`.
- Prüfen läuft außerhalb des UI-Threads; Ergebnisse gehen per Nachricht an den Editor (ADR 0007).

## Umsetzung (M11)

Ohne Freigabe gilt L2: `franko-spell::hunspell` lädt `libhunspell` zur Laufzeit (`libloading`, ISC –
steckt über wgpu schon im Baum) und sucht die Wörterbücher in den oben genannten Ordnern. Fehlen
Bibliothek oder Wörterbuch, gibt es keine Sprachen; der Verfassen-Dialog sagt das. Kodierung des
Wörterbuchs (UTF-8 oder ISO-8859-x) wird beachtet. Der Test „Feher“ → „Fehler“ läuft mit der echten
Bibliothek und einem kleinen Wörterbuch und wird übersprungen, wenn `libhunspell` fehlt.

Windows und macOS (`franko-spell::win`, `franko-spell::mac`) nutzen die Prüfung des Systems:
Windows die Spell Checking API (`ISpellCheckerFactory`, Crate `windows`), macOS `NSSpellChecker`
(Crate `objc2-app-kit`); beide Crates stecken über winit schon im Baum. Der Test „Feher“ → „Fehler“
läuft dort mit den Wörterbüchern des CI-Rechners und wird übersprungen, wenn Deutsch fehlt. Unter
Windows ruft Franko die API nur aus Threads im Multithread-Apartment auf, unter macOS jeden Aufruf
in einem eigenen Autorelease-Pool.

Gibt der Maintainer MPL-2.0 für `spellbook` frei, ersetzt ein zweites Backend hinter demselben Trait
die Bibliothek; Benutzerwörterbuch, Ausklammern und Oberfläche bleiben gleich.
