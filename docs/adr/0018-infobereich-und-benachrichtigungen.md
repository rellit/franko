# 0018 – Infobereich und Benachrichtigungen: eigenes D-Bus unter Linux, `tray-icon`/`notify-rust` sonst

- **Status:** angenommen
- **Datum:** 2026-12-17
- **Meilenstein:** M14

## Kontext

M14 verlangt ein Symbol im Infobereich mit der Zahl der Ungelesenen im gemeinsamen Posteingang,
„Schließen minimiert in den Infobereich“ und Benachrichtigungen für neue Mails, deren Klick die
Mail öffnet. Das Konzept nennt `tray-icon` und `notify-rust`. Randbedingungen:

- **Lizenzen:** nur permissiv (CLAUDE.md, `deny.toml`).
- **Linux:** `tray-icon` zieht dort GTK 3 (`gtk`, `libappindicator`) in die Binary und braucht
  eine GTK-Hauptschleife neben Iced/winit; `libappindicator` wird zur Laufzeit per `dlopen`
  geladen und fehlt auf vielen Systemen. `notify-rust` 4.19 bringt unter Linux `zbus` 6 mit,
  Franko nutzt bereits `zbus` 5 (Secret Service, Kontakte) – zwei D-Bus-Stacks in einer Binary.
- `ksni` (StatusNotifierItem in Rust) steht unter **Unlicense** und ist damit nicht zugelassen.
- GNOME zeigt StatusNotifierItems nur mit der AppIndicator-Erweiterung. Ohne Infobereich darf
  „Schließen“ das Fenster nicht unauffindbar verstecken.

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| `tray-icon` + `notify-rust` überall | eine Codebasis, Konzept wörtlich | Linux: GTK 3 + zweite Hauptschleife, zweites `zbus` | MIT/Apache-2.0 (GTK selbst LGPL, dynamisch) |
| `ksni` unter Linux | fertige SNI-Implementierung | Unlicense nicht erlaubt | Unlicense |
| Linux: eigenes StatusNotifierItem + `com.canonical.dbusmenu` + `org.freedesktop.Notifications` über das vorhandene `zbus` 5; Windows/macOS: `tray-icon` + `notify-rust` | kein GTK, ein D-Bus-Stack, erkennt fehlenden Infobereich (kein `StatusNotifierWatcher`) | ~400 Zeilen eigener D-Bus-Code | MIT/Apache-2.0 |

## Entscheidung

Unter Linux spricht Franko StatusNotifierItem, dbusmenu und Benachrichtigungen selbst über `zbus` 5
(Blocking-API, eigener Thread); unter Windows und macOS nutzt es `tray-icon` 0.28 und
`notify-rust` 4.19 ohne Default-Features. Das Symbol mit Plakette zeichnet `tiny-skia` (schon über
Iced im Baum).

## Folgen

- Code: `crates/franko-app/src/desktop/` (`linux.rs`, `native.rs`, `icon.rs`), Ereignisse über einen
  globalen Kanal als Iced-`Subscription`. Ohne Plattenspeicher (Tests, Startzeitmessung) startet
  nichts davon.
- Ohne Infobereich (kein Watcher, Registrierung schlägt fehl) meldet die Einstellung das, und
  „Schließen“ beendet Franko wie gewohnt.
- macOS: Klick auf eine Benachrichtigung braucht einen wartenden Thread je Meldung; Franko begrenzt
  das auf 16 gleichzeitig. Windows und macOS sind in CI gebaut, aber nur Linux ist lokal
  ausprobiert – manuelle Prüfung je Plattform steht in der M14-Datei.
- Neue Mails: Franko merkt sich je Posteingang die höchste UID; der erste Abgleich nach dem Start
  setzt nur die Marke, gemeldet werden ungelesene Mails darüber, mehr als drei als Sammelmeldung
  (`franko_core::notify`).
