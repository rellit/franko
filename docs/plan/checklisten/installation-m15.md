# Installations-Checkliste auf frischen Systemen (M15)

Abnahmekriterium M15: „Installation und Start auf frischen Systemen: Windows 11, Ubuntu LTS, Arch, Fedora, macOS (aktuell und Vorversion) – Checkliste abgehakt.“ Von Hand mit den Paketen eines Release-Laufs (Probelauf oder Vorabversion `v1.0.0-rc.N`), je System in einer frischen VM bzw. einem frischen Benutzerkonto. Ablauf und Dateinamen: `../RELEASE.md`, Anwenderhilfe `erste-schritte/installation.md`.

Die Windows-Systeme ohne „Visual C++ Redistributable“ (unter *Apps → Installierte Apps* nicht vorhanden): Franko muss ohne starten (ADR 0019).

Spalten: **W** Windows 11 x64 · **WA** Windows 11 ARM64 · **U** Ubuntu LTS (AppImage und tar.gz) · **A** Arch (AUR `franko-bin`) · **F** Fedora (AppImage) · **M** macOS aktuell · **MV** macOS Vorversion. Eintragen: ✓, ✗ mit Issue-Nummer, oder – (entfällt).

| Schritt | W | WA | U | A | F | M | MV |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Paket laden, Prüfsumme gegen `SHA256SUMS` stimmt | | | | | | | |
| Installieren wie in der Hilfe beschrieben (MSI bzw. `winget install --manifest`, AppImage, tar.gz nach `~/.local`, `yay -S franko-bin`, `.dmg` nach „Programme“) | | | | | | | |
| Warnung beim ersten Start wie in der Hilfe (SmartScreen: **Weitere Informationen → Trotzdem ausführen**; macOS: **Dennoch öffnen**) | | | | | | | |
| Eintrag im Startmenü bzw. Anwendungsmenü/Launchpad mit Franko-Symbol | | | | | | | |
| Fenster öffnet, Symbol in Taskleiste/Dock | | | | | | | |
| Konto einrichten, Verbindung testen, Ordner erscheinen | | | | | | | |
| Passwort im Schlüsselbund: nach Neustart von Franko keine Passwortabfrage | | | | | | | |
| Mail lesen (Text und HTML), Mail senden | | | | | | | |
| Rechtschreibprüfung mit dem Wörterbuch des Systems | | | | | | | |
| Benachrichtigung bei neuer Mail; Symbol im Infobereich | | | | | | | |
| **Über Franko** zeigt Version und Build-Tag `v1.0.0` | | | | | | | |
| Erneut installieren (neuere Version oder gleiches Paket) ersetzt die alte ohne Doppel-Eintrag | | | | | | | |
| Deinstallieren entfernt Programm und Menüeintrag; Einstellungen und Cache bleiben (Ordner laut Hilfe) | | | | | | | |
