# 0012 – Statusleiste, Vorrang für geöffnete Mails und schlanker Mailkopf

- **Status:** angenommen
- **Datum:** 2026-12-16
- **Meilenstein:** Feedback nach M10 (erster Test mit echtem Konto)

## Kontext

Beim ersten Start mit einem großen echten Konto stand unter dem Konto lange „Verbinde …“, geöffnete Mails zeigten
minutenlang „Inhalt wird vom Server geladen …“, und nichts zeigte, ob Franko noch arbeitet. Ursache: Die Engine
arbeitete Befehle (auch „Inhalt dieser Mail holen“) erst nach dem vollständigen Abgleich und dem Vorladen aller Inhalte
ab und meldete „online“ erst danach. Dazu liefen lange Absender und Betreffe in die Icons bzw. Knöpfe daneben, und der
Mailkopf trug fünf Knöpfe (HTML/Text, Details, Quelltext, eigenes Fenster), die selten gebraucht werden. Franko soll
„plain und lean“ sein.

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| Fortschritt nur in der Kontozeile der Ordnerleiste | kein neuer Bereich | zu wenig Platz für Ordner und Zahlen, mehrere Konten unübersichtlich | – |
| **Statusleiste unten über die ganze Breite** | ein fester Ort für „was läuft gerade“, je Konto und Ordner; Platz für Probleme | eine Zeile weniger für die Liste | – |
| Mailkopf-Knöpfe behalten, nur abschneiden | keine Umgewöhnung | Kopf bleibt unruhig | – |
| **Knöpfe in ein „…“-Menü** | ruhiger Kopf, Funktionen bleiben | ein Klick mehr | – |
| `pick_list` als Menü | fertig in Iced | Menü nur so breit wie der Knopf, nur Text | MIT |
| **eigenes Widget `MenuButton`** | Menü als beliebiges Element (gleiche Karte wie die anderen Menüs), rechtsbündig, findbar in Tests | ~250 Zeilen eigener Code | – |

## Entscheidung

Die Engine bedient angeforderte Mailinhalte zwischen zwei Ordnern bzw. zwei Vorlade-Paketen vorrangig und meldet ihre
Tätigkeit (`Event::Activity`: Ordner mit „x von y neuen Mails“, Vorladen „x von y“, Mail holen, Änderungen übertragen,
wartet); die App zeigt das in einer Statusleiste unten im Hauptfenster (Höhe `statusBarHeight` = 28 px) und nennt das
Konto während des ersten Abgleichs „Synchronisiere …“. Der Mailkopf zeigt rechts nur noch ein unauffälliges „…“, das
die Ansichten als Menü anbietet. Lange Texte in Liste und Kopf werden abgeschnitten. Tab wechselt in allen Fenstern
außer dem Hauptfenster die Eingabefelder, beschränkt auf das eigene Fenster.

## Folgen

- `franko-imap`: `sync::Activity`, Vorrang über `Pending` (Befehle werden zwischen Ordnern eingesammelt), Fortschritt aus
  `sync_folder` und `prefetch` je Paket; Test `opened_mail_jumps_the_sync_and_progress_is_reported`.
- `franko-app`: `status.rs` (reine Logik, Unit-Tests), Statusleiste in `ui/main_window.rs`, `SyncStatus::Syncing`,
  `ui/menu_button.rs`, `Reader::menu` (Esc schließt), `ui/focus.rs` (Tab ringsum, je Fenster).
- Iced: Feature `web-colors` eingeschaltet (Text wird wie im Browser gemischt; ohne wirkte Schrift dünn und unscharf).
- Hilfe: `erste-schritte/oberflaeche.md`, `lesen/mails-lesen.md`, `referenz/tastenkuerzel.md`, `hilfe/fehlerbehebung.md`.
- Design: Regeln 10 und 11 in `docs/design/DESIGN.md`.
