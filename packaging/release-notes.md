
### Downloads

| System | Datei | Hinweis |
| --- | --- | --- |
| Windows 10/11, x64 | `franko-@VERSION@-windows-x86_64.msi` | Installer für alle Benutzer mit Eintrag im Startmenü; auch per `winget install rellit.Franko` |
| Windows 10/11, ARM64 | `franko-@VERSION@-windows-aarch64.msi` | wie oben, für ARM-Geräte |
| Windows (portabel) | `franko-@VERSION@-windows-<arch>.zip` | entpacken und `franko.exe` starten |
| macOS 11 oder neuer | `franko-@VERSION@-macos-universal.dmg` | für Apple Silicon und Intel: Franko in „Programme“ ziehen |
| Linux | `franko-@VERSION@-linux-<arch>.AppImage` | ausführbar machen und starten, ohne Installation |
| Linux (portabel) | `franko-@VERSION@-linux-<arch>.tar.gz` | `bin/franko` direkt starten oder `bin` und `share` nach `~/.local` kopieren |
| Arch Linux | AUR `franko-bin` | z. B. `yay -S franko-bin` |

`<arch>` ist `x86_64` (Intel/AMD) oder `aarch64` (ARM64).

**Noch nicht signiert.** Windows SmartScreen kann beim ersten Start warnen: **Weitere Informationen → Trotzdem ausführen**. macOS meldet, dass Franko nicht geöffnet werden kann: im Finder mit Rechtsklick → **Öffnen**, oder unter **Systemeinstellungen → Datenschutz & Sicherheit → Dennoch öffnen** einmalig erlauben.

Prüfsummen stehen in `SHA256SUMS`: `sha256sum --check --ignore-missing SHA256SUMS` (macOS: `shasum -a 256 --check --ignore-missing SHA256SUMS`).

Anleitung: <https://franko-mail.org/erste-schritte/installation/> · English: <https://franko-mail.org/en/erste-schritte/installation/>
