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

- [x] Korpus von HTML-Mails rendert ohne Absturz; Snapshot-Vergleich für 20 Referenz-Mails. — `franko-html/tests/engine.rs::corpus_renders_and_matches_snapshots` (Korpus `tests/fixtures/html/01–20`, Vergleich als Graustufen-Miniatur mit Toleranz), dazu `hidpi_tiles_cover_the_document`, `renderer_thread_serves_layout_tiles_and_links`.
- [x] Bei Regel „Nie“ erreicht kein einziger Request den Test-HTTP-Server (Test zählt Requests). — `franko-app/tests/html.rs::rule_never_sends_no_request`; Spam: `spam_never_loads_automatically`.
- [x] „Einmal laden“ lädt nur für diese Mail; „Immer für diesen Absender“ wirkt auf die nächste Mail desselben Absenders (Test). — `html.rs::load_once_and_always_for_sender`; Domain und Entfernen: `always_for_domain_and_removal`; „Vertrauenswürdige Absender“: `trusted_senders_include_people_you_wrote_to`; Regellogik: `franko-core/src/external.rs` (Unit-Tests).
- [x] `<script>`, `onload=`, `<form>`, `<iframe>` werden entfernt (Unit-Tests mit Angriffs-Fixtures). — `franko-html/src/sanitize.rs` (Unit-Tests), `engine.rs::scripts_never_reach_the_engine_and_links_resolve`, Fixture `07-angriff-skripte.html`.
- [x] `cid:`-Bilder erscheinen ohne Netz. — `engine.rs::cid_images_appear_without_network` (Pixel geprüft), `html.rs::cid_images_without_network` (App: keine Leiste, kein Request, nicht doppelt als Anhang).
- [x] Requests tragen weder Cookies noch Referrer (Test-Server prüft Header). — `franko-net/src/http.rs::no_cookies_no_referrer_no_agent` (Server setzt Cookie, Weiterleitung), `html.rs::load_once_and_always_for_sender` (Kopfzeilen der App-Requests); Limits: `limits_and_errors`.

## Tests

Sanitizer-Unit-Tests, Snapshot-Tests der Engine, lokaler Test-HTTP-Server.

## Anwenderhilfe

`lesen/mails-lesen.md` (HTML/Text), `lesen/bilder-und-datenschutz.md`.

## Offene Punkte

- **Engine:** Blitz 0.3.0-beta.7 (ADR 0002, angenommen); MPL-2.0 nur für die Stylo-Familie freigegeben (`deny.toml`, `about.toml`). Praxistest: 1282 HTML-Mails aus dem Cache des Maintainers, seit dem Fix zu B7 verliert keine mehr Text (23.12.2026).
- **„Nie automatisch“:** Ausdrücklich freigegebene Absender/Domains laden auch bei „Nie“ – sonst wären „Immer für diesen Absender/diese Domain“ bei der Standardregel wirkungslos. In Hilfe und HILFE-ANNAHMEN so beschrieben.
- **Regel pro Konto:** wirkt (`[account] images`, Standard „wie global“), die Einstellungsseite dafür kommt mit M14.
- **Netz:** kein System-Proxy, keine Sperre für Adressen im lokalen Netz; Zeitlimit 20 s, 8 MB je Inhalt, höchstens 64 Adressen und 3 Abrufrunden je Mail.
- **Bereinigung:** `<link rel=stylesheet>` wird entfernt (nur `<style>` und Inline-Stile wirken); externe Schriften per `@font-face` gelten als externer Inhalt.
- **Darstellung:** Text in der HTML-Fassung war zunächst nicht markierbar; seit Backlog B11 markierbar und kopierbar (Auswahl im Render-Thread, Markierung in der festen Farbe von Blitz). Skalierung folgt dem Hauptfenster; Mail-Fenster auf einem Bildschirm mit anderer Skalierung werden mit der des Hauptfensters gerendert. Kacheln 512 px hoch, Dokumente höchstens 60 000 px.
- **Breite:** Ist eine Mail breiter als die Anzeige, sind die Kacheln so breit wie der Inhalt (höchstens 4 000 px) und die Anzeige scrollt waagerecht; zerfällt eine Mail in schmaler Anzeige, gilt ihre Fassung in 680 px (Backlog B7, teilweise).
- **Lokal:** Docker-Integrationstests liefen hier nicht (Kernelmodule nach Update); in CI grün.
