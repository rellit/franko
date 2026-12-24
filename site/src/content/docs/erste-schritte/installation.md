---
title: Installation
description: Franko auf Linux, Windows und macOS installieren, aktualisieren und entfernen.
sidebar:
  order: 1
---

## Systemvoraussetzungen

| | Mindestens |
| --- | --- |
| Linux | Aktuelle Distribution mit Wayland oder X11, x64 oder ARM64 |
| Windows | Windows 10 (64 Bit) oder neuer, x64 oder ARM64 |
| macOS | Eine der beiden aktuellen Hauptversionen, Apple Silicon oder Intel |
| Grafik | Vulkan, DirectX 12 oder Metal; ohne passende Grafik fällt Franko auf Software-Rendering zurück (langsamer) |
| Postfach | Ein E-Mail-Konto mit IMAP-Zugang und SMTP-Versand |

Franko braucht keine Zusatzsoftware. Für die [Rechtschreibprüfung](../../schreiben/rechtschreibung/) nutzt es die Wörterbücher deines Systems.

## Linux

Die Pakete gibt es für `x86_64` (Intel/AMD) und `aarch64` (ARM64). Franko läuft auf Distributionen, die mindestens so aktuell sind wie Ubuntu 22.04 oder Debian 12 (glibc 2.35), also auch auf aktuellem Fedora und openSUSE. RHEL 9 und seine Ableger sind zu alt.

Für Debian, Ubuntu, Linux Mint, Fedora und openSUSE gibt es ein eigenes Paket-Repository: [packages.rellit.de](https://packages.rellit.de). Du richtest es einmal ein, danach kommen Updates mit den normalen Systemupdates.

**Debian, Ubuntu, Linux Mint:**

```sh
sudo install -d -m 0755 /etc/apt/keyrings
sudo curl -fsSLo /etc/apt/keyrings/rellit-packages.asc https://packages.rellit.de/rellit-packages.asc
sudo curl -fsSLo /etc/apt/sources.list.d/rellit.sources https://packages.rellit.de/rellit.sources
sudo apt update
sudo apt install franko
```

**Fedora:**

```sh
sudo curl -fsSLo /etc/yum.repos.d/rellit.repo https://packages.rellit.de/rellit.repo
sudo dnf install franko
```

**openSUSE:**

```sh
sudo zypper addrepo --refresh https://packages.rellit.de/rellit.repo
sudo zypper install franko
```

dnf und zypper fragen beim ersten Mal, ob du dem Schlüssel des Repositorys vertraust. Sein Fingerabdruck:

```text
3D62 EB89 76BB F1ED 5B00 69B4 4F63 DC65 E51C 5E82
```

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

**`.deb` oder `.rpm` ohne Repository:** Lade die Datei von der [Release-Seite](https://github.com/rellit/franko/releases), vergleiche die [Prüfsumme](#download-prüfen) und installiere sie. Neue Versionen installierst du dann von Hand. Für ARM64 enden die Namen auf `_arm64.deb` und `.aarch64.rpm`.

```sh
sudo apt install ./franko_*_amd64.deb                           # Debian, Ubuntu, Linux Mint
sudo dnf install ./franko-*.x86_64.rpm                          # Fedora
sudo zypper install --allow-unsigned-rpm ./franko-*.x86_64.rpm  # openSUSE
```

Damit Franko Passwörter sicher speichern kann, braucht es einen **Schlüsselbund-Dienst** (Secret Service), etwa GNOME Keyring oder KWallet. Auf den üblichen Desktops ist er bereits aktiv. Fehlt er, fragt Franko bei jedem Start nach den Passwörtern.

## Windows

Die Pakete sind nicht signiert. Windows warnt deshalb beim Start oder blockiert sie, wenn Smart App Control aktiv ist. [Was das bedeutet und was du tun kannst](#warum-warnt-windows-vor-franko)

Lade den Installer von der [Release-Seite](https://github.com/rellit/franko/releases) und führe ihn aus:

| Rechner | Datei |
| --- | --- |
| Intel oder AMD (x64) | `franko-<Version>-windows-x86_64.msi` |
| ARM (z. B. Snapdragon) | `franko-<Version>-windows-aarch64.msi` |

Der Installer richtet Franko für alle Benutzer ein und legt einen Eintrag im Startmenü an.

Ohne Installation geht es mit dem ZIP-Archiv `franko-<Version>-windows-x86_64.zip` (bzw. `-aarch64.zip`): entpacken und `franko.exe` starten.

**winget: kommt noch.** Das Paket ist eingereicht, aber noch nicht aufgenommen. Bis dahin nimm das MSI oder das ZIP.

<!-- Anker der anderen Sprache: src/lang-redirect.js nimmt ihn beim Umleiten mit. -->
<span id="why-does-windows-warn-about-franko"></span>

### Warum warnt Windows vor Franko?

Franko ist ein neues Projekt. Unsere Windows-Pakete sind nicht digital signiert, und Windows kennt die Dateien noch nicht. Deshalb erscheint beim Start eine Warnung. Sie bedeutet nicht, dass Windows etwas Schädliches gefunden hat, sondern dass es Franko nicht einschätzen kann.

**„Der Computer wurde durch Windows geschützt“ (SmartScreen):** Klicke auf **Weitere Informationen** und dann auf **Trotzdem ausführen**. Die Warnung kann bei jeder neuen Version wiederkommen.

**Windows blockiert Franko ganz, ohne „Trotzdem ausführen“:** Dann ist wahrscheinlich **Smart App Control** aktiv, eine Schutzfunktion von Windows 11. Sie lässt keine Ausnahme für einzelne Programme zu, Franko läuft auf diesem PC deshalb zurzeit nicht. Wir raten davon ab, sie nur für Franko auszuschalten. Auf Firmenrechnern kann auch eine Richtlinie deiner IT der Grund sein.

**Prüfen, ob die Datei echt ist:** Lade Franko nur von unserer [Release-Seite auf GitHub](https://github.com/rellit/franko/releases) und vergleiche die [Prüfsumme mit `SHA256SUMS`](#download-prüfen). Der Quelltext ist offen, und GitHub baut die Pakete öffentlich nachvollziehbar daraus.

**Warum signiert ihr nicht einfach?** Zertifikate kosten Geld und müssen regelmäßig erneuert werden, und auch frisch signierte Programme können anfangs eine Warnung auslösen. Kostenlose Angebote für Open Source setzen voraus, dass ein Projekt schon bekannt ist. Das sind wir noch nicht.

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

## E-Mail-Links mit Franko öffnen

Nach der Installation über `.deb`, `.rpm`, AUR oder Archiv in `~/.local` (Linux) bzw. über das MSI (Windows) kannst du Franko als Programm für E-Mail-Links wählen. Von selbst macht Franko sich nicht zum Standard.

- **Linux:** in den Einstellungen deines Desktops unter **Standardanwendungen** bei **E-Mail**, oder im Terminal:

```sh
xdg-settings set default-url-scheme-handler mailto franko.desktop
```

- **Windows:** **Einstellungen → Apps → Standard-Apps → Franko**, dann Franko für **MAILTO** festlegen.

Ein Klick auf eine E-Mail-Adresse im Browser öffnet dann ein Verfassen-Fenster. Empfänger, Cc, Bcc, Betreff und Text übernimmt Franko aus dem Link, Anhänge nie. Gesendet wird erst, wenn du auf **Senden** klickst. AppImage und ZIP melden sich beim System nicht an. Unter macOS geht es noch nicht.

## Download prüfen

Auf der Release-Seite liegt die Datei `SHA256SUMS` mit den Prüfsummen aller Pakete. Lade sie in denselben Ordner wie das Paket und prüfe:

```sh
sha256sum --check --ignore-missing SHA256SUMS          # Linux
shasum -a 256 --check --ignore-missing SHA256SUMS      # macOS
```

Unter Windows zeigt `Get-FileHash franko-<Version>-windows-x86_64.msi` in PowerShell die Prüfsumme an; vergleiche sie mit der Zeile in `SHA256SUMS`.

## Aktualisieren

Franko prüft beim Start, ob es eine neue Version gibt, und zeigt dann einen Hinweis. Es aktualisiert sich nicht selbst. Aktualisiere über denselben Weg, über den du installiert hast (Systemupdate, dein AUR-Helfer, neues `.deb` oder `.rpm`, neues AppImage, neues MSI oder `.dmg`). Die Prüfung lässt sich unter **Einstellungen → Allgemein** abschalten.

## Deinstallieren

Entferne Franko über die Systemsteuerung, deinen Paketmanager oder durch Löschen der App. Einstellungen und Cache bleiben dabei liegen. Wenn du alles entfernen willst, lösche zusätzlich diese Ordner:

| System | Einstellungen | Cache und Daten |
| --- | --- | --- |
| Linux | `~/.config/franko` | `~/.local/share/franko`, `~/.cache/franko` |
| Windows | `%APPDATA%\Franko` | `%LOCALAPPDATA%\Franko` |
| macOS | `~/Library/Application Support/Franko` | `~/Library/Application Support/Franko`, `~/Library/Caches/Franko` |

Das Paket-Repository entfernst du unter Linux so. Nutzt du auch Strax daraus, lass es stehen:

```sh
sudo rm /etc/apt/sources.list.d/rellit.sources /etc/apt/keyrings/rellit-packages.asc  # Debian, Ubuntu, Linux Mint
sudo rm /etc/yum.repos.d/rellit.repo                                                  # Fedora
sudo zypper removerepo rellit                                                         # openSUSE
```

Gespeicherte Passwörter löschst du im Schlüsselbund deines Systems (Einträge beginnen mit „franko“), oder du entfernst vorher die Konten in Franko.

## Aus dem Quellcode bauen

Du brauchst eine aktuelle [Rust-Toolchain](https://rustup.rs/) (mindestens 1.98). Unter Linux zusätzlich die Entwicklungspakete für Wayland/X11 und D-Bus (die genaue Liste steht im README des Repos).

```sh
git clone https://github.com/rellit/franko.git
cd franko
cargo run --release -p franko-app
```
