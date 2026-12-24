# Installations-Checkliste auf frischen Systemen (M15)

Abnahmekriterium M15: „Installation und Start auf frischen Systemen: Windows 11, Ubuntu LTS, Arch, Fedora, macOS (aktuell und Vorversion) – Checkliste abgehakt.“ Von Hand mit den Paketen eines Release-Laufs (Probelauf oder Vorabversion `v1.0.0-rc.N`), je System in einer frischen VM bzw. einem frischen Benutzerkonto. Ablauf und Dateinamen: `../RELEASE.md`, Anwenderhilfe `erste-schritte/installation.mdx`.

Die Windows-Systeme ohne „Visual C++ Redistributable“ (unter *Apps → Installierte Apps* nicht vorhanden): Franko muss ohne starten (ADR 0019).

**Stand 23.12.2026:** Windows und Linux sind von Tim bestätigt („passt“, tägliche Nutzung seit 0.9), einschließlich Infobereich, Benachrichtigungen, echter Anbieter und Mails aus Thunderbird und Outlook. Die Bestätigung gilt pauschal, deshalb sind die Zeilen unten nicht einzeln abgehakt.

## Was noch zu tun ist

**macOS** (aktuell und Vorversion, je ein frisches Benutzerkonto, am besten einmal Apple Silicon und einmal Intel):

1. `.dmg` laden, Prüfsumme vergleichen, Franko nach **Programme** ziehen.
2. Ersten Start wie in der Hilfe erlauben (**Dennoch öffnen**). Meldet macOS die App als „beschädigt“, stimmt die Ad-hoc-Signatur nicht: `codesign --verify --deep --verbose /Applications/Franko.app` und das Ergebnis notieren.
3. Konto einrichten, Franko beenden und neu starten: keine Passwortabfrage, Eintrag „franko: …“ in der Schlüsselbundverwaltung.
4. Symbol in der Menüleiste: erscheint, zeigt die Zahl der ungelesenen Mails, Klick öffnet das Fenster, das Menü geht auf.
5. Benachrichtigung bei neuer Mail: Absender ist „Franko“, Klick öffnet die Mail.
6. Zahl der ungelesenen Mails: Mail empfangen, lesen, nächste empfangen – sie darf nicht hochzählen (Fehler bis 0.11.0 unter Linux).
7. Schließen in den Infobereich, Beenden mit Cmd+Q, Tastenkürzel mit Cmd statt Strg.
8. Neuere Version darüberziehen, App löschen: Einstellungen und Cache bleiben.
9. Klick auf eine E-Mail-Adresse im Browser öffnet **nicht** Franko; das ist bekannt (ADR 0024).

**Mit deb und rpm** (Debian 12, Ubuntu 24.04, Fedora, openSUSE Tumbleweed; Installation, `--version`, Update und Entfernen prüft CI in Containern, es bleibt die Oberfläche):

1. Installieren wie in der Hilfe, Franko aus dem Anwendungsmenü starten: Eintrag und Symbol sind da, das Fenster öffnet sich.
2. Konto einrichten, neu starten: keine Passwortabfrage.
3. Franko für `mailto:` wählen (`xdg-settings set default-url-scheme-handler mailto franko.desktop`) und einen Link anklicken.

**Mit 0.12.0, Windows und Linux** (neu, noch nicht Teil der Bestätigung):

1. Windows (MSI): Franko steht unter **Einstellungen → Apps → Standard-Apps** und lässt sich für `MAILTO` wählen; nach dem Deinstallieren ist der Eintrag weg.
2. Linux: `xdg-settings set default-url-scheme-handler mailto franko.desktop`, danach `xdg-open 'mailto:test@example.org?subject=Test'`.
3. Beide: Link im Browser anklicken, einmal bei laufendem und einmal bei beendetem Franko. Es öffnet sich genau ein Verfassen-Fenster und kein zweites Franko.
4. Die Zahl in der Taskleiste verschwindet, wenn alles gelesen ist, und beginnt nicht von vorn hochzuzählen.

## Alle Schritte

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
| Adresse im Browser anklicken öffnet ein Verfassen-Fenster (Franko ist Standard für `mailto:`) | | | | | | – | – |
