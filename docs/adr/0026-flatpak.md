# 0026 – Flatpak aus dem fertigen Archiv, selbst gehostet

- **Status:** Angenommen (Tim, 24.12.2026)
- **Datum:** 2026-12-24
- **Meilenstein:** M15, letzter Schritt von ADR 0025

## Kontext

Flatpak erreicht auch Systeme, für die es kein eigenes Paket gibt, und sperrt Franko in eine Sandbox. Flathub scheidet aus: Dort sind mit KI erstellte Manifeste nicht erlaubt.

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| **`flatpak build-finish`, `build-export`, `build-bundle`** aus dem tar.gz | dasselbe Programm wie in allen Paketen, kein SDK, Sekunden statt Minuten, ARM64 auf jedem Rechner | kein Manifest im üblichen Format | LGPL-2.1 (nur Bauwerkzeug) |
| `flatpak-builder` mit Manifest | üblicher Weg | lädt SDK (über 600 MB) in jedem Lauf, zweites Werkzeug | LGPL-2.1 |
| Bau aus den Quellen in der Sandbox | unabhängig vom Archiv | alle Crates vorab auflisten, dritter Release-Bau | – |

## Entscheidung

`packaging/linux/flatpak.sh` baut je Architektur ein Bündel `franko-<v>-linux-<arch>.flatpak`, das wie deb und rpm am Release hängt. `rellit/packages` nimmt die neueste Version in das signierte Repository `packages.rellit.de/flatpak` auf; eingerichtet wird es über `franko.flatpakref`. Kennung `org.franko_mail.Franko`, Laufzeit `org.freedesktop.Platform` 26.08 von Flathub.

**Rechte:** Netzwerk, Wayland, X11 nur ohne Wayland, Grafikkarte, Schlüsselbund, Benachrichtigungen, Infobereich. Kein Zugriff auf Dateien: Dateidialoge, Browser und das Öffnen von Dateien laufen über die Portale.

**Im Programm** (`desktop::in_flatpak`):

- Fenster, Benachrichtigungen und die Zahl in der Taskleiste nennen die Flatpak-Kennung, sonst ordnet der Desktop sie nicht dem Starter zu.
- Das Symbol im Infobereich meldet sich mit dem eindeutigen Namen der D-Bus-Verbindung an. Der übliche Name mit Prozessnummer wäre in jeder Sandbox fast gleich und bräuchte ein weiteres Recht.
- Franko fragt nicht selbst nach Updates; die Einstellungen sagen, dass sie über Flatpak kommen.

## Folgen

- **Passwörter:** Der Schlüsselbund kennt keine Trennung zwischen Programmen. Mit dem Recht darauf kann Franko, wie ohne Flatpak, auch fremde Einträge lesen.
- **Adressbücher des Systems** bleiben gesperrt, weil das Recht Zugriff auf alle Kontakte gäbe. Die Einstellung sagt das.
- **Einstellungen und Konten** liegen unter `~/.var/app/org.franko_mail.Franko`, getrennt von einer anderen Installation.
- **Anhänge hineinziehen** (nur unter X11 möglich) kann scheitern, weil die Sandbox die Datei nicht sieht. Der Dateidialog geht immer.
- **Laufzeit:** 26.08 bekommt etwa zwei Jahre Updates; danach `runtime` in `flatpak.sh` anheben.
- **Platz:** rund 60 MB auf GitHub Pages für beide Architekturen, nur die neueste Version.
- Erst Versionen mit diesen Änderungen eignen sich, 0.13.0 also nicht.

## Geprüft am 24.12.2026

In eigener D-Bus-Sitzung unter Xvfb mit nachgestelltem Infobereich, Benachrichtigungsdienst und Portal: Start, Fensterkennung, Symbol mit Menü, Klick auf eine Meldung, Zahl in der Taskleiste, Browser und Datei öffnen, `mailto:` an ein laufendes Franko, Passwort im Schlüsselbund speichern, lesen und löschen (ohne das Recht scheitert es), Rechtschreibprüfung mit den Wörterbüchern der Laufzeit, kein Zugriff auf das Home-Verzeichnis, Evolution und systemd. Repository: Installation, Update, Entfernen; veränderter Index und veränderte Inhalte werden abgelehnt.

Auf Tims Desktop (Wayland) installiert, gestartet und von Tim freigegeben.

Nicht einzeln geprüft: Anmeldung mit OAuth2, Dateidialoge, KDE, ARM64 (nur gebaut).
