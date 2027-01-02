
### Downloads

**Windows:** Die Pakete sind nicht signiert. Windows warnt deshalb beim Start oder blockiert sie, wenn Smart App Control aktiv ist. [Was das bedeutet und was du tun kannst](https://franko-mail.org/erste-schritte/installation/#warum-warnt-windows-vor-franko)

**Windows (English):** The packages aren't signed. Windows therefore warns when you start them, or blocks them if Smart App Control is on. [What this means and what you can do](https://franko-mail.org/en/erste-schritte/installation/#why-does-windows-warn-about-franko)

| System | Datei | Hinweis |
| --- | --- | --- |
| Debian 12, Ubuntu 22.04, Linux Mint oder neuer | `sudo apt install franko` | [Paket-Repository einmal einrichten](https://franko-mail.org/erste-schritte/installation/#linux) · [English](https://franko-mail.org/en/erste-schritte/installation/#linux); einzeln: `franko_@VERSION@-1_<amd64 oder arm64>.deb` |
| Fedora, openSUSE | `sudo dnf install franko`, `sudo zypper install franko` | wie oben; einzeln: `franko-@VERSION@-1.<arch>.rpm` |
| Linux, alle Distributionen | `flatpak install https://packages.rellit.de/franko.flatpakref` | Flatpak mit Updates; einzeln: `franko-@VERSION@-linux-<arch>.flatpak` |
| Linux | `franko-@VERSION@-linux-<arch>.AppImage` | ausführbar machen und starten, ohne Installation |
| Linux (portabel) | `franko-@VERSION@-linux-<arch>.tar.gz` | `bin/franko` direkt starten oder `bin` und `share` nach `~/.local` kopieren |
| Arch Linux | AUR `franko-bin`, aus den Quellen: `franko` | z. B. `yay -S franko-bin` |
| Windows 10/11 | `winget install rellit.Franko` | neue Versionen erscheinen dort nach der Prüfung durch Microsoft, oft etwas später |
| Windows 10/11, x64 | `franko-@VERSION@-windows-x86_64.msi` | Installer für alle Benutzer mit Eintrag im Startmenü |
| Windows 10/11, ARM64 | `franko-@VERSION@-windows-aarch64.msi` | wie oben, für ARM-Geräte |
| Windows (portabel) | `franko-@VERSION@-windows-<arch>.zip` | entpacken und `franko.exe` starten |
| macOS 11 oder neuer | `franko-@VERSION@-macos-universal.dmg` | für Apple Silicon und Intel: Franko in „Programme“ ziehen |

`<arch>` ist `x86_64` (Intel/AMD) oder `aarch64` (ARM64).

**macOS:** Franko ist noch nicht von Apple signiert. macOS meldet beim ersten Start, dass Franko nicht geöffnet werden kann: im Finder mit Rechtsklick → **Öffnen**, oder unter **Systemeinstellungen → Datenschutz & Sicherheit → Dennoch öffnen** einmalig erlauben.

Prüfsummen stehen in `SHA256SUMS`: `sha256sum --check --ignore-missing SHA256SUMS` (macOS: `shasum -a 256 --check --ignore-missing SHA256SUMS`).

Anleitung: <https://franko-mail.org/erste-schritte/installation/> · English: <https://franko-mail.org/en/erste-schritte/installation/>
