# 0024 – `mailto:`-Links: anmelden ja, Standard bleibt Sache des Nutzers

- **Status:** angenommen (Entscheidung Tim, 23.12.2026); macOS offen
- **Datum:** 2026-12-23
- **Meilenstein:** M15

## Kontext

Bisher meldeten Starter und MSI Franko bewusst nicht als Mailprogramm an (ADR 0019). Tim hat entschieden, dass Franko `mailto:`-Links annimmt. Das System startet dafür `franko mailto:…`. Franko hatte bis dahin weder Programmargumente noch eine Erkennung, ob es schon läuft; ein zweiter Prozess auf demselben Cache wäre die Folge jedes Klicks.

Der Link kommt von fremden Webseiten. Er darf nichts auslösen, was man nicht sieht.

## Optionen: Übergabe an ein laufendes Franko

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| zweiter Prozess öffnet selbst ein Fenster | kein neuer Weg | zwei Abgleiche und zwei Postausgänge auf demselben Cache | – |
| Crate `single-instance`/`interprocess` | fertig | neue Abhängigkeit für wenige Zeilen | MIT/Apache-2.0 |
| D-Bus-Aktivierung | unter Linux üblich | nur Linux; der Starter hieße nach der D-Bus-Kennung | – |
| **Unix-Socket im Datenordner, Named Pipe unter Windows, mit tokio** | keine neue Abhängigkeit, je Profil getrennt, nur für den Nutzer | eigener kleiner Code (`instance.rs`) | – |

## Entscheidung

- **Anmelden, nicht vordrängen:** Der Starter nennt `MimeType=x-scheme-handler/mailto`, das MSI trägt Franko unter „Standard-Apps“ ein (`RegisteredApplications`, ProgID `Franko.Url.mailto`). Zum Standard macht es nur der Nutzer in den Einstellungen seines Systems; Franko fragt nicht danach.
- **Übergabe:** Läuft Franko mit demselben Profil, reicht der neue Prozess den Link weiter und beendet sich. Angenommen wird nur eine Zeile, die mit `mailto:` beginnt, höchstens 64 KB lang. Antwortet niemand innerhalb von zwei Sekunden, startet Franko normal.
- **Inhalt:** An, Cc, Bcc, Betreff und Text (RFC 6068). Alles andere bleibt unbeachtet, vor allem `attach`. Steuerzeichen und Umbrüche in Adressen und Betreff fallen weg. Cc und Bcc sind im Fenster sichtbar. Franko verschickt nie von selbst.
- **Adressen in Mails:** Ein Klick auf eine Adresse in einer Mail öffnet ein Verfassen-Fenster in Franko statt des Standardprogramms.
- **Portable Fassungen** (ZIP, tar.gz ohne Installation, AppImage) melden nichts an.

**macOS bleibt offen.** Dort kommt der Link nicht als Argument, sondern als Apple Event. Iced 0.14 reicht es nicht durch, und ein eigener Empfänger braucht `unsafe` (Objective-C), das nur `franko-spell` darf. Die Info.plist meldet Franko deshalb weiter nicht an. Zu klären, wenn macOS geprüft wird: warten, bis Iced es kann, oder eine zweite Ausnahme für `unsafe`.

## Folgen

- Neu: `franko-core/src/mailto.rs`, `franko-app/src/instance.rs`; tokio in `franko-app` mit `net` und `io-util`.
- Ein zweiter Start **ohne** Link öffnet weiterhin ein zweites Franko (unverändert, Offener Punkt in M15).
- Hilfe: `erste-schritte/installation.mdx` (de/en). ADR 0019 verweist hierher.
- Auf Windows ist die Anmeldung ungeprüft, bis das nächste MSI installiert ist (`docs/plan/checklisten/installation-m15.md`).
