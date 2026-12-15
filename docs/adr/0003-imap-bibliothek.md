# 0003 – IMAP-Bibliothek: eigene Sitzungsschicht auf `imap-proto`

- **Status:** angenommen
- **Datum:** 2026-12-15
- **Meilenstein:** M01

## Kontext

Das Konzept nennt `imap-next`/`imap-codec` als Favoriten und `async-imap` als Alternative. Franko
braucht IDLE, AUTHENTICATE mit eigenen SASL-Verfahren (M02, SCRAM mit Channel-Binding),
CONDSTORE/QRESYNC samt VANISHED, NOTIFY (RFC 5465), saubere Literale mit 8-Bit-Inhalt und vor allem
Fehlertoleranz: Ein Server, der eine unbekannte oder leicht kaputte Antwort schickt, darf die
Verbindung nicht unbrauchbar machen. Die Lizenz-Policy erlaubt alle drei Kandidaten.

Spike: `spikes/imap-lib` (nicht im Workspace). Er prüft beide Parser an einem Korpus typischer
Server-Macken und spielt mit `async-imap` eine Sitzung gegen einen geskripteten Server im selben
Prozess ab (`cd spikes && cargo run -p spike-imap-lib`).

## Messwerte

Parser-Toleranz (eine Zeile = eine Server-Antwort):

| Antwort | imap-codec 2.0.0-alpha.10 | imap-proto 0.17 |
| --- | --- | --- |
| Greeting mit `CAPABILITY` und Leerzeichen vor `]` | ok | ok |
| `* CAPABILITY …` mit Leerzeichen am Ende | ok | ok |
| `* LIST` mit Special-Use und mit Literal-Namen | ok | ok |
| `* STATUS … HIGHESTMODSEQ` | ok | ok |
| `* OK [HIGHESTMODSEQ n]` | ok | ok |
| `* n FETCH (UID MODSEQ FLAGS RFC822.SIZE BODY[…] {20}` + UTF-8-Literal | ok | ok |
| `* VANISHED (EARLIER) 1:5,9` | ok | ok |
| `* n FETCH (… ENVELOPE (…))` mit kodiertem Betreff | ok | ok |
| `* XUNKNOWN some vendor extension` | **Fehler** | **Fehler** |

Sitzung mit `async-imap` 0.12 (geskripteter Server):

| Schritt | Ergebnis |
| --- | --- |
| Greeting, `AUTHENTICATE PLAIN` mit Fortsetzungsanfrage (eigener `Authenticator`) | ok |
| `ENABLE QRESYNC` als roher Befehl (`run_command_and_check_ok`) | ok |
| `SELECT (CONDSTORE)` mit `HIGHESTMODSEQ`, `UIDVALIDITY` | ok |
| `VANISHED` kommt als unsolicited response im Kanal an | ok |
| `NOTIFY SET …` als roher Befehl | ok |
| `UID FETCH` mit 8-Bit-Literal | ok |
| `IDLE`: `* 4 EXISTS` kommt nach 51 ms an, `DONE` sauber | ok |
| unbekannte Antwort `* XUNKNOWN` während `NOOP` | **Fehler:** der Befehl scheitert mit einem I/O-Parsefehler, das getaggte `OK` geht verloren |

Weitere Befunde aus dem Quelltext:

- `imap-next` 0.3.4 rahmt Nachrichten unabhängig vom Parser (Zeile + Literale) und verwirft eine
  unlesbare Nachricht mit `Error::MalformedMessage` – das ist das richtige Verhalten. Aber:
  `imap-types` 2.0.0-alpha.8 kennt **keinen NOTIFY-Befehl und keinen rohen Befehl**; NOTIFY ginge nur
  über einen Fork des Codecs. Die Codec-Crates sind seit Langem im Alpha-Stadium.
- `async-imap` reicht Parsefehler von `imap-proto` als `io::Error` durch, ohne die Nachricht zu
  verwerfen (`imap_stream.rs`). Der Kanal für unsolicited responses ist auf 100 Einträge begrenzt und
  muss aktiv geleert werden.
- `imap-proto` selbst ist ausgereift (VANISHED, MODSEQ, ENABLED, Special-Use, ENVELOPE, BODYSTRUCTURE)
  und hat keine Laufzeit-Abhängigkeiten außer `nom`.

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| A: `imap-next` + `imap-codec` | sans-I/O, robuste Rahmung, typisierte Befehle | kein NOTIFY und keine rohen Befehle; Alpha-Codec; eigener SASL-Ablauf über Events umständlich | MIT/Apache-2.0 |
| B: `async-imap` | fertige Sitzung, rohe Befehle, IDLE, `Authenticator` | eine unbekannte Antwort lässt den laufenden Befehl scheitern; begrenzter Kanal; wenig Kontrolle über Zeitlimits und Abbruch | MIT/Apache-2.0 |
| **C: eigene Sitzungsschicht auf `imap-proto`** | volle Kontrolle: Rahmung mit Literalen, unbekannte Antworten überspringen, NOTIFY/QRESYNC als Text, eigene SASL-Verfahren (M02 verlangt sie ohnehin), Zeitlimits und Abbruch je Befehl | mehr eigener Code (Rahmung, Befehle, IDLE, ca. 1.000 Zeilen) und eigene Tests | MIT/Apache-2.0 (`imap-proto`, `nom`) |

## Entscheidung

`franko-imap` bekommt eine **eigene, schlanke Sitzungsschicht über tokio** und nutzt **`imap-proto`
0.17 nur als Parser**: Die Schicht rahmt Antworten selbst (Zeile, `{n}`/`{n+}`-Literale), übergibt
jede vollständige Antwort an `imap-proto` und überspringt Antworten, die der Parser nicht kennt
(Log: nur das erste Wort, kein Inhalt). Befehle werden als Text mit korrektem Quoting bzw. Literalen
geschrieben; SASL, IDLE und NOTIFY sind eigener Code.

## Folgen

- M02: `franko-imap` mit Rahmung, Befehlsschreiber, Capability-Auswertung, `STARTTLS`, `LOGIN` und
  `AUTHENTICATE` (SASL aus eigenem Modul). Unit-Tests gegen geskriptete Antworten inklusive
  unbekannter und kaputter Zeilen; Integrationstests gegen Dovecot.
- M03: `SELECT`/`EXAMINE` mit `CONDSTORE`/`QRESYNC`, `UID FETCH`, `IDLE`, `NOTIFY` bauen auf derselben
  Schicht auf.
- Konzept, Bausteine-Tabelle: IMAP-Zeile auf „eigene Sitzungsschicht, Parser `imap-proto`“ geändert.
- `imap-next`/`imap-codec` werden nicht eingebunden; erneut prüfen, wenn `imap-codec` 2.0 stabil ist
  und NOTIFY unterstützt.
