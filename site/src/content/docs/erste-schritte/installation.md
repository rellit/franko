---
title: Installation
description: Franko auf Windows, Linux und macOS installieren, aktualisieren und entfernen.
sidebar:
  order: 1
---

:::note[winget]
Alle Pakete unten liegen auf der [Release-Seite](https://github.com/rellit/franko/releases), im AUR gibt es `franko-bin`. Über winget gibt es Franko, sobald Microsoft das Paket aufgenommen hat; bis dahin nimm unter Windows das MSI oder das ZIP.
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

Alternativ lädst du den Installer von der [Release-Seite](https://github.com/rellit/franko/releases) und führst ihn aus:

| Rechner | Datei |
| --- | --- |
| Intel oder AMD (x64) | `franko-<Version>-windows-x86_64.msi` |
| ARM (z. B. Snapdragon) | `franko-<Version>-windows-aarch64.msi` |

Der Installer richtet Franko für alle Benutzer ein und legt einen Eintrag im Startmenü an. Weil er noch nicht digital signiert ist, kann Windows SmartScreen warnen: Klicke auf **Weitere Informationen** und dann **Trotzdem ausführen**.

Ohne Installation geht es mit dem ZIP-Archiv `franko-<Version>-windows-x86_64.zip` (bzw. `-aarch64.zip`): entpacken und `franko.exe` starten.

## Linux

Die Pakete gibt es für `x86_64` (Intel/AMD) und `aarch64` (ARM64). Franko läuft auf Distributionen, die mindestens so aktuell sind wie Ubuntu 22.04 (glibc 2.35).

**Arch Linux und Derivate** (AUR):

```sh
yay -S franko-bin
```

**Alle Distributionen** (AppImage): Lade `franko-<Version>-linux-x86_64.AppImage` von der [Release-Seite](https://github.com/rellit/franko/releases), mache die Datei ausführbar und starte sie:

```sh
chmod +x franko-*-linux-x86_64.AppImage
./franko-*-linux-x86_64.AppImage
```

**Ohne AppImage** (Archiv): `franko-<Version>-linux-x86_64.tar.gz` enthält das Programm unter `bin/franko` und Starter, Symbol und Beschreibung unter `share/`. Du kannst `bin/franko` direkt starten oder beides in deinen Benutzerordner kopieren, dann erscheint Franko im Anwendungsmenü:

```sh
tar xzf franko-*-linux-x86_64.tar.gz
cp -r franko-*-linux-x86_64/bin franko-*-linux-x86_64/share ~/.local/
```

Damit Franko Passwörter sicher speichern kann, braucht es einen **Schlüsselbund-Dienst** (Secret Service), etwa GNOME Keyring oder KWallet. Auf den üblichen Desktops ist er bereits aktiv. Fehlt er, fragt Franko bei jedem Start nach den Passwörtern.

## E-Mail-Links mit Franko öffnen

Nach der Installation über MSI oder winget (Windows) bzw. AUR oder Archiv in `~/.local` (Linux) kannst du Franko als Programm für E-Mail-Links wählen. Von selbst macht Franko sich nicht zum Standard.

- **Windows:** **Einstellungen → Apps → Standard-Apps → Franko**, dann Franko für **MAILTO** festlegen.
- **Linux:** in den Einstellungen deines Desktops unter **Standardanwendungen** bei **E-Mail**, oder im Terminal:

```sh
xdg-settings set default-url-scheme-handler mailto franko.desktop
```

Ein Klick auf eine E-Mail-Adresse im Browser öffnet dann ein Verfassen-Fenster. Empfänger, Cc, Bcc, Betreff und Text übernimmt Franko aus dem Link, Anhänge nie. Gesendet wird erst, wenn du auf **Senden** klickst. AppImage und ZIP melden sich beim System nicht an. Unter macOS geht es noch nicht.

## macOS

Lade `franko-<Version>-macos-universal.dmg` von der [Release-Seite](https://github.com/rellit/franko/releases). Es läuft auf Macs mit Apple Silicon und mit Intel. Öffne das Image und ziehe Franko in den Ordner **Programme**.

:::note[Erster Start auf dem Mac]
Franko ist für macOS noch nicht von Apple signiert und notarisiert. Beim ersten Start meldet macOS deshalb, dass die App nicht geöffnet werden kann. So erlaubst du sie einmalig:

1. Versuche, Franko zu öffnen, und schließe die Meldung.
2. Öffne **Systemeinstellungen → Datenschutz & Sicherheit**.
3. Scrolle nach unten zu „Franko wurde blockiert …“ und klicke auf **Dennoch öffnen**.
4. Bestätige mit deinem Passwort oder Touch ID.

Bis macOS 14 geht es auch kürzer: Klicke im Ordner **Programme** mit der rechten Maustaste auf Franko, wähle **Öffnen** und bestätige mit **Öffnen**.

Danach startet Franko normal.
:::

## Download prüfen

Auf der Release-Seite liegt die Datei `SHA256SUMS` mit den Prüfsummen aller Pakete. Lade sie in denselben Ordner wie das Paket und prüfe:

```sh
sha256sum --check --ignore-missing SHA256SUMS          # Linux
shasum -a 256 --check --ignore-missing SHA256SUMS      # macOS
```

Unter Windows zeigt `Get-FileHash franko-<Version>-windows-x86_64.msi` in PowerShell die Prüfsumme an; vergleiche sie mit der Zeile in `SHA256SUMS`.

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

Du brauchst eine aktuelle [Rust-Toolchain](https://rustup.rs/) (mindestens 1.98). Unter Linux zusätzlich die Entwicklungspakete für Wayland/X11 und D-Bus (die genaue Liste steht im README des Repos).

```sh
git clone https://github.com/rellit/franko.git
cd franko
cargo run --release -p franko-app
```
