---
title: Installation
description: Franko auf Windows, Linux und macOS installieren, aktualisieren und entfernen.
sidebar:
  order: 1
---

:::caution[Noch keine Version veröffentlicht]
Franko befindet sich in Entwicklung. Die Paketquellen unten gelten ab Version 1.0; bis dahin kannst du Franko [aus dem Quellcode bauen](#aus-dem-quellcode-bauen).
:::

## Systemvoraussetzungen

| | Mindestens |
| --- | --- |
| Windows | Windows 10 (64 Bit) oder neuer, x64 oder ARM64 |
| Linux | Aktuelle Distribution mit Wayland oder X11, x64 oder ARM64 |
| macOS | Eine der beiden aktuellen Hauptversionen, Apple Silicon oder Intel |
| Grafik | Vulkan, DirectX 12 oder Metal; ohne passende Grafik fällt Franko auf Software-Rendering zurück (langsamer) |
| Postfach | Ein E-Mail-Konto mit IMAP-Zugang und SMTP-Versand |

Franko braucht keine Zusatzsoftware. Für die [Rechtschreibprüfung](../../schreiben/rechtschreibung/) nutzt es die Wörterbücher deines Systems.

## Windows

Mit **winget** in einer Eingabeaufforderung oder PowerShell:

```powershell
winget install rellit.Franko
```

Alternativ lädst du den Installer (`.msi`) von der [Release-Seite](https://github.com/rellit/franko/releases) und führst ihn aus. Weil der Installer noch nicht digital signiert ist, kann Windows SmartScreen warnen: Klicke auf **Weitere Informationen** und dann **Trotzdem ausführen**.

## Linux

**Arch Linux und Derivate** (AUR):

```sh
yay -S franko-bin
```

**Alle Distributionen** (AppImage): Lade `Franko-<Version>-x86_64.AppImage` von der [Release-Seite](https://github.com/rellit/franko/releases), mache die Datei ausführbar und starte sie:

```sh
chmod +x Franko-*.AppImage
./Franko-*.AppImage
```

Damit Franko Passwörter sicher speichern kann, braucht es einen **Schlüsselbund-Dienst** (Secret Service), etwa GNOME Keyring oder KWallet. Auf den üblichen Desktops ist er bereits aktiv. Fehlt er, fragt Franko bei jedem Start nach den Passwörtern.

## macOS

Lade `Franko-<Version>.dmg` von der [Release-Seite](https://github.com/rellit/franko/releases), öffne das Image und ziehe Franko in den Ordner **Programme**.

:::note[Erster Start auf dem Mac]
Franko ist für macOS noch nicht von Apple signiert und notarisiert. Beim ersten Start meldet macOS deshalb, dass die App nicht geöffnet werden kann. So erlaubst du sie einmalig:

1. Versuche, Franko zu öffnen, und schließe die Meldung.
2. Öffne **Systemeinstellungen → Datenschutz & Sicherheit**.
3. Scrolle nach unten zu „Franko wurde blockiert …“ und klicke auf **Dennoch öffnen**.
4. Bestätige mit deinem Passwort oder Touch ID.

Danach startet Franko normal. Prüfe vorher die SHA-256-Prüfsumme auf der Release-Seite, wenn du sichergehen willst, dass die Datei unverändert ist.
:::

## Aktualisieren

Franko prüft beim Start, ob es eine neue Version gibt, und zeigt dann einen Hinweis. Es aktualisiert sich nicht selbst. Aktualisiere über denselben Weg, über den du installiert hast (`winget upgrade rellit.Franko`, dein AUR-Helfer, neues AppImage oder `.dmg`). Die Prüfung lässt sich unter **Einstellungen → Allgemein** abschalten.

## Deinstallieren

Entferne Franko über die Systemsteuerung, deinen Paketmanager oder durch Löschen der App. Einstellungen und Cache bleiben dabei liegen. Wenn du alles entfernen willst, lösche zusätzlich diese Ordner:

| System | Einstellungen | Cache und Daten |
| --- | --- | --- |
| Windows | `%APPDATA%\Franko` | `%LOCALAPPDATA%\Franko` |
| Linux | `~/.config/franko` | `~/.local/share/franko`, `~/.cache/franko` |
| macOS | `~/Library/Application Support/Franko` | `~/Library/Application Support/Franko`, `~/Library/Caches/Franko` |

Gespeicherte Passwörter löschst du im Schlüsselbund deines Systems (Einträge beginnen mit „franko“), oder du entfernst vorher die Konten in Franko.

## Aus dem Quellcode bauen

Du brauchst eine aktuelle [Rust-Toolchain](https://rustup.rs/) (mindestens 1.88). Unter Linux zusätzlich die Entwicklungspakete für Wayland/X11 und D-Bus (die genaue Liste steht im README des Repos).

```sh
git clone https://github.com/rellit/franko.git
cd franko
cargo run --release -p franko-app
```
