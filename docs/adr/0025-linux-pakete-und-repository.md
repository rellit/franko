# 0025 – deb und rpm mit nFPM, gemeinsames Paket-Repository auf GitHub Pages

- **Status:** angenommen (Übergabe vom 24.12.2026); Flatpak offen
- **Datum:** 2026-12-24
- **Meilenstein:** M15

## Kontext

Debian, Ubuntu, Mint, Fedora und openSUSE sind die verbreitetsten Linux-Distributionen; dort gab es Franko nur als AppImage und Archiv, ohne Updates über das System. Strax hat denselben Bedarf und denselben Maintainer.

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| **nFPM 2.44.1** | eine Datei für deb und rpm, packt das fertige Programm | kein Quellpaket | MIT (nur Bauwerkzeug) |
| cargo-deb und cargo-generate-rpm | Rust-Werkzeuge | zwei Konfigurationen | MIT |
| PPA bei Launchpad | in Ubuntu bekannt | nur Quellpakete, Bau ohne Netz, kein Debian | – |
| **Eigenes Repository `rellit/packages`** auf GitHub Pages | ein Schlüssel und eine Einrichtung für Strax und Franko | 1 GB je Site, 100 GB Datenverkehr im Monat als Richtwert | – |

## Entscheidung

`packaging/linux/package.sh` baut deb und rpm für x86_64 und ARM64 mit nFPM aus demselben Baum wie das tar.gz. Das Repository <https://packages.rellit.de> entsteht in `rellit/packages`: Jeder Lauf baut es aus den zwei neuesten Releases beider Projekte vollständig neu, signiert es, installiert daraus in Containern und veröffentlicht es dann.

- **Abhängigkeiten:** X11, Wayland, xkbcommon und D-Bus lädt Franko zur Laufzeit; sie stehen von Hand in `nfpm.yaml`. rpm nennt Bibliotheken statt Paketnamen, weil Fedora und openSUSE verschieden benennen.
- **Erkennung:** Nur deb und rpm enthalten `share/franko/package-format`. Findet Franko die Datei neben `bin/`, nennt der Hinweis auf neue Versionen die Paketverwaltung.
- **Symboltabelle:** `strip = "symbols"` im Release-Profil. Franko wertet keine Backtraces aus, Panics nennen Datei und Zeile weiterhin; das Programm schrumpft unter Linux von 93 auf 73 MB. Das gilt für alle Pakete.
- **Feste Signaturzeit:** `rellit/packages` signiert rpm-Dateien mit der Bauzeit des Pakets statt der Uhrzeit. Sonst änderte jeder Neubau ihre Prüfsumme, und zwischengespeicherte Metadaten passten nicht mehr.
- **Mindestsystem:** glibc 2.35 (Ubuntu 22.04, Debian 12).

## Folgen

- Neu: `packaging/linux/nfpm.yaml`, `lintian-overrides`, `test-packages.sh`, Job `packages` in `publish.yml`, `franko --version` für die Pakettests.
- Die Hilfe beschreibt zuerst die Installation der Dateien. Die Befehle für das Repository kommen dazu, sobald es erreichbar ist.
- **Flatpak** folgt als letzter Schritt: eigenes Repository unter `packages.rellit.de/flatpak`, Kennung `org.franko_mail.Franko`, mit eigener ADR. Flathub ist damit nicht gemeint; dort sind mit KI erstellte Manifeste nicht erlaubt.
