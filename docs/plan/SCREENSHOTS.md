# Screenshots für Website und Hilfe

Die Bilder in `site/src/assets/screens/` zeigen die **echte App**, nicht die Entwürfe aus
`docs/design/screens/`. Sie entstehen headless und reproduzierbar:

```sh
tools/screenshots.sh
```

## Wie es funktioniert

- `crates/franko-app/tests/screenshots.rs` (Test `website_screenshots`, `#[ignore]`) startet zwei Mock-IMAP-Server
  (`franko_imap::testing`) mit erfundenen Konten – **Privat**/**Arbeit** bzw. **Personal**/**Work** – und
  einem Dutzend Mails mit Datum relativ zu jetzt („heute“, „gestern“, Wochentage). Personen, Firmen und Adressen
  sind ausgedacht (`example.org`, `*.example`).
- Die App gleicht ab wie im Betrieb (Cache im Speicher), dann zeichnet der Iced-Simulator jedes Fenster mit
  tiny-skia im Faktor 2 (1440 × 900 → 2880 × 1800 Pixel) – ohne Fensterrahmen des Systems, mit Frankos eigener
  Fensterleiste.
- Ordnernamen kommen vom Server: Für englische Bilder startet der Mock-Server mit `Mailstore::english()`
  (Sent, Drafts, Trash …), für deutsche mit dem Standard (Gesendet, Entwürfe, Papierkorb …).
- Jede Mail hat je Konto eine eigene Message-ID; gleiche IDs in zwei Konten gelten im gemeinsamen Posteingang als
  dieselbe Mail und fehlen dann im Bild.
- **Nichts vom Rechner, auf dem das Skript läuft:** Ohne Datenordner (Cache im Speicher) liest Franko weder die
  Adressbücher des Systems noch Wörterbücher des Nutzers. Das Adressbuch im Bild „Kontakte“ ist erfunden und wird
  per `ContactsMsg::SystemLoaded` eingespielt. Ebenso die Rechtschreibprüfung: `ShotChecker` mit genau einer
  Sprache (`de-DE` bzw. `en-US`), damit das Verfassen-Bild nicht davon abhängt, welche Wörterbücher installiert sind.
  Vor dem Commit jedes neue Bild ansehen: keine echten Namen,
  Adressen oder Zahlen.
- Die Oberflächensprache gilt prozessweit; das Skript ruft den Test deshalb je Sprache einmal auf
  (`FRANKO_SCREENSHOTS=de|en`). Jeder Aufruf schreibt hell und dunkel.

## Dateien

| Bild | Deutsch (`screens/`) | Englisch (`screens/en/`) |
| --- | --- | --- |
| Hauptfenster | `franko-hauptfenster-hell.png`, `…-dunkel.png` | `franko-hauptfenster-light.png`, `…-dark.png` |
| Verfassen (Antwort) | `franko-verfassen-hell.png`, `…-dunkel.png` | `franko-verfassen-light.png`, `…-dark.png` |
| Einstellungen → Sonderordner | `franko-sonderordner-hell.png`, `…-dunkel.png` | `franko-sonderordner-light.png`, `…-dark.png` |
| Einstellungen → Kontakte | `franko-kontakte-hell.png`, `…-dunkel.png` | `franko-kontakte-light.png`, `…-dark.png` |
| Einstellungen → Signaturen | `franko-signaturen-hell.png`, `…-dunkel.png` | `franko-signaturen-light.png`, `…-dark.png` |
| Über Franko | `franko-about.png` (noch Entwurf, bis das Fenster mit M14 kommt) | – |

Deutsche Seiten binden die Bilder aus `screens/` ein, englische die aus `screens/en/`. Die Startseite zeigt
hell oder dunkel passend zum gewählten Farbschema der Website.

## Ein neues Bild aufnehmen

1. In `website_screenshots` den Zustand herstellen (Nachrichten an die App schicken wie in den übrigen Tests,
   Fenster mit `Message::WindowOpened` anmelden) und `shoot(…, "name")` aufrufen.
2. Testdaten in `german()` und `english()` ergänzen – immer beide, erfunden, ohne echte Marken.
3. `tools/screenshots.sh` ausführen, Bilder ansehen, in den Hilfeseiten beider Sprachen einbinden.

## Wann neu erzeugen

Nach jeder sichtbaren Änderung an den gezeigten Fenstern, spätestens vor einem Release. Die Bilder liegen im
Repository; ein Diff in `site/src/assets/screens/` zeigt im Pull Request, was sich geändert hat.
