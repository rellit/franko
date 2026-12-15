# M05 – HTML & externe Inhalte

**Ziel:** HTML-Mails werden sicher und gut lesbar dargestellt; externe Inhalte werden nur nach Freigabe geladen.

**Voraussetzungen:** M04, ADR 0002 (HTML-Engine; Entscheidung des Maintainers) · **Konzept:** Formate, Bilder und externe Inhalte

## Umfang

- `franko-html`: Trait `HtmlRenderer` + Adapter für die gewählte Engine; austauschbar.
- Bereinigung mit `ammonia` vor jeder Darstellung: kein JavaScript, keine Formulare, keine Frames, keine Event-Attribute.
- `multipart/related`: `cid:`-Bilder aus der Mail direkt anzeigen.
- Externe Inhalte: standardmäßig blockiert; Hinweisleiste „Einmal laden · Immer für diesen Absender · Immer für diese Domain“; Regel global und pro Konto (Nie / Vertrauenswürdige Absender / Immer); in der Spam-Rolle nie automatisch.
- Abruf externer Inhalte über eigenen HTTP-Client ohne Cookies, ohne Referrer, mit Timeout und Größenlimit.
- Umschalter „HTML / Text“ in der Kopfzeile; Präferenz in den Einstellungen.
- Links: Ziel vor dem Öffnen anzeigen; Öffnen im System-Browser.

## Abnahmekriterien

- [ ] Korpus von HTML-Mails rendert ohne Absturz; Snapshot-Vergleich für 20 Referenz-Mails.
- [ ] Bei Regel „Nie“ erreicht kein einziger Request den Test-HTTP-Server (Test zählt Requests).
- [ ] „Einmal laden“ lädt nur für diese Mail; „Immer für diesen Absender“ wirkt auf die nächste Mail desselben Absenders (Test).
- [ ] `<script>`, `onload=`, `<form>`, `<iframe>` werden entfernt (Unit-Tests mit Angriffs-Fixtures).
- [ ] `cid:`-Bilder erscheinen ohne Netz.
- [ ] Requests tragen weder Cookies noch Referrer (Test-Server prüft Header).

## Tests

Sanitizer-Unit-Tests, Snapshot-Tests der Engine, lokaler Test-HTTP-Server.

## Anwenderhilfe

`lesen/mails-lesen.md` (HTML/Text), `lesen/bilder-und-datenschutz.md`.

## Offene Punkte
