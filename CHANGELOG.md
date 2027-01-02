# Changelog

Alle nennenswerten Änderungen an Franko stehen in dieser Datei. Das Format folgt [Keep a Changelog](https://keepachangelog.com/de/1.1.0/), die Versionsnummern folgen [Semantic Versioning](https://semver.org/lang/de/).

Bis zur Version 1.0 entsteht Franko in Meilensteinen ([Roadmap](docs/plan/ROADMAP.md)). Meilensteine werden nur lokal gebaut und nicht veröffentlicht; ihre Stände stehen deshalb unter „Unreleased“. Zu einem Release wird „Unreleased“ zu `## [<Version>] - JJJJ-MM-TT`; der Release-Workflow nimmt diesen Abschnitt als Text des GitHub-Releases (`docs/plan/RELEASE.md`). Einträge bitte einzeilig halten: GitHub zeigt jeden Zeilenumbruch im Release-Text an.

## [Unreleased]

### In Arbeit

- **Bis 1.0:** Prüfung unter macOS, Durchsicht der Anwenderhilfe mit Tastatur- und Screenreader-Durchgang.

## [0.14.3] - 2027-01-02

### Hinzugefügt

- Windows: Franko gibt es jetzt über winget, `winget install rellit.Franko`.

### Sicherheit

- Aktualisierte Bausteine schließen vier Sicherheitslücken: Stark verschachteltes CSS konnte Franko beim Einlesen formatierter Texte abstürzen lassen (`ammonia`, RUSTSEC-2026-0756); unter Linux konnten andere Programme über D-Bus die Verbindung trennen, blockieren oder viel Speicher belegen (`zbus` und `zvariant`, RUSTSEC-2026-0740, -0741, -0752).

## [0.14.2] - 2026-12-29

### Hinzugefügt

- Gmail und Google Workspace: Beim Einrichten und nach einer abgelehnten Anmeldung erklärt Franko, dass Google ein App-Passwort verlangt, und öffnet auf Klick die passende Seite im Google-Konto.
- Reihenfolge der Konten ändern: Rechtsklick auf das Konto oder in den Einstellungen auf der Kontoseite, **Nach oben** und **Nach unten**.
- **Einstellungen → Darstellung → Abstand zwischen Konten**: Abstand in der Ordnerleiste zwischen dem letzten Ordner eines Kontos und dem Namen des nächsten (**Kein**, **Mittel**, **Groß**).
- Ordner mit Unterordnern lassen sich in der Ordnerleiste zuklappen, mit dem Pfeil oder mit **←** und **→**.
- **Senden und empfangen**: Das Symbol neben der Zahl der Nachrichten, **F5** oder ein Rechtsklick auf Ordner und Konto holen neue Mails sofort und senden, was im Postausgang wartet.
- Die Kontoseite in den Einstellungen weist auf nicht abonnierte Ordner hin und abonniert sie auf Klick.

### Behoben

- Gmail: Franko zeigte statt der Labels nur den leeren Ordner „[Gmail]“, weil Gmail Labels als nicht abonniert meldet. Jetzt erscheinen alle Ordner, die Gmail per IMAP anbietet.
- Gesendet, Entwürfe, Spam, Papierkorb und Archiv blieben leer, wenn sie am Server nicht abonniert waren. Andere nicht abonnierte Ordner lädt Franko jetzt beim Öffnen.

### Geändert

- Franko merkt sich, welche Konten und Ordner zugeklappt sind, auch über den Neustart.

## [0.14.1] - 2026-12-28

Sicherheitsupdate für Linux.

### Sicherheit

- Linux: Eine fehlerhaft behandelte D-Bus-Nachricht eines anderen lokalen Programms konnte Franko vom Schlüsselbund und von den Benachrichtigungen abschneiden (RUSTSEC-2026-0724, behoben mit `zbus` 5.19.1).

### Behoben

- Linux (Wayland): **+** direkt nach **Abbrechen** im Fenster **Konto hinzufügen** öffnet kein leeres Fenster mehr.

## [0.14.0] - 2026-12-24

Franko als Flatpak, Franko zum Selbstkompilieren im AUR, und das Fenster **Konto hinzufügen** liegt unter Linux wieder vorn.

### Hinzugefügt

- Arch Linux: Neben `franko-bin` gibt es im AUR das Paket `franko`, das Franko aus den Quellen baut.
- Linux: Franko als Flatpak über `packages.rellit.de`, abgeschottet und ohne Zugriff auf deine Dateien.

### Behoben

- Linux (Wayland): Das Fenster **Konto hinzufügen** liegt beim ersten Start vor dem Hauptfenster, und **+** holt es wieder nach vorn. Dasselbe gilt für die Fenster **Passwort** und **Über Franko**.

## [0.13.0] - 2026-12-24

Pakete für Debian, Ubuntu, Linux Mint, Fedora und openSUSE.

### Hinzugefügt

- Linux: Pakete für Debian, Ubuntu und Linux Mint (`.deb`) sowie Fedora und openSUSE (`.rpm`), jeweils für x86_64 und ARM64. Ist Franko so installiert, nennt der Hinweis auf eine neue Version die Paketverwaltung.
- `franko --version` gibt die Version aus.

### Geändert

- Das Programm ist unter Linux rund 20 MB kleiner.

## [0.12.1] - 2026-12-24

Kleine Korrektur: Betreffs mit verstecktem Zeilenumbruch, etwa von Google Play, sind in der Mailliste wieder lesbar.

### Behoben

- Mails, deren Betreff einen versteckten Zeilenumbruch enthält (etwa von Google Play), zeigen ihren Betreff in der Liste wieder vollständig. Schon geladene Mails korrigiert Franko beim ersten Start.

## [0.12.0] - 2026-12-23

Bedienung und Tempo: E-Mail-Links öffnen in Franko, Menüs gehen mit der Tastatur, viele Anhänge stehen in einer Liste, das Fenster kommt zurück, wie es war, und Konversationen öffnen dreimal so schnell. Viele HTML-Mails, die bisher Inhalt verloren, erscheinen jetzt vollständig.

### Hinzugefügt

- Franko nimmt E-Mail-Links (`mailto:`) an: Linux und Windows (MSI) bieten es als Standardprogramm an, ein Klick im Browser öffnet ein ausgefülltes Verfassen-Fenster im laufenden Franko (ADR 0024).
- Kontextmenüs und die Menüs **…** lassen sich mit der Tastatur bedienen: Menütaste oder **Shift+F10**, **F10** für das Menü der Aktionsleiste, dann Pfeiltasten, **Enter** und **Esc**.
- Bilder in der Anhangleiste erscheinen als kleine Vorschau.
- Franko merkt sich Größe, Lage und Zustand (maximiert) des Hauptfensters und stellt sie beim nächsten Start wieder her. Unter Wayland legt das System die Lage selbst fest.
- Ab drei Anhängen fasst die Anhangleiste sie zu einem Knopf zusammen, der sie zum Öffnen und Speichern aufklappt.
- OpenPGP: Franko liest auch mit bzip2 komprimierte Nachrichten.
- IMAP: Franko überträgt komprimiert (`COMPRESS=DEFLATE`), fragt den Stand aller Ordner in einem Schritt ab (`LIST-STATUS`) und nutzt `UTF8=ACCEPT` und `ID`, wenn der Server es anbietet. Mit `ID` nennt es dem Mailserver nur Name und Version.

### Geändert

- Ordner als Konversationen öffnen rund dreimal so schnell: 90–95 ms statt 310 ms bei 100.000 Mails. Beim ersten Start rechnet Franko die Zuordnung für den vorhandenen Cache einmal aus.
- Eine Antwort ohne Verweise schließt sich bei gleichem Betreff auch einer Konversation an, deren erste Mail fehlt.
- OpenPGP-Nachrichten, die sich auf mehr als 256 MB entpacken, öffnet Franko nicht mehr; so kann eine präparierte Mail nicht den Speicher füllen.
- Das Einstellungsfenster ist größer (1180 × 820 statt 1000 × 700).
- Ein Klick auf eine E-Mail-Adresse in einer Mail öffnet ein Verfassen-Fenster in Franko statt des Standard-Mailprogramms.

### Behoben

- Franko stürzte beim Start ab, wenn sich die Grafik nicht einrichten ließ, etwa auf manchen virtuellen Maschinen mit Windows ARM64. Jetzt startet es mit Software-Darstellung neu.
- Einstellungen: **Schlüssel & Zertifikate** ragte in der Navigation aus seiner Zeile.
- HTML-Mails verloren Inhalt, wenn sie Tabellenzellen als Block darstellen (etwa GitHub-Benachrichtigungen und viele Newsletter); sie erscheinen jetzt vollständig, auch in schmaler Vorschau (B7).
- Linux: Die Zahl am Symbol in der Taskleiste zählte mit jeder Mail hoch, auch wenn alles gelesen war (B13).

## [0.11.0] - 2026-12-23

OpenPGP vollständig: Dein Schlüssel geht per Autocrypt mit jeder Mail mit, Schlüssel anderer übernimmst du nach Bestätigung und findest sie in Schlüsselverzeichnissen, den eigenen veröffentlichst, verlängerst, widerrufst und überträgst du direkt in Franko.

### Hinzugefügt

- OpenPGP: Franko schickt deinen öffentlichen Schlüssel mit jeder Mail im Mailkopf mit (Autocrypt), signierte Mails tragen zusätzlich `OpenPGP:`; an der Identität abschaltbar (**Meinen Schlüssel mitschicken (Autocrypt)**), auf Wunsch auch als Anhang (**Öffentlichen Schlüssel anhängen**) (M17).
- Mitgeschickte Schlüssel anderer (Autocrypt, Anhang, Gossip) übernimmt Franko nur nach Bestätigung: Leiste im Mailkopf mit **Schlüssel übernehmen** / **Nicht übernehmen** (mit **Rückgängig**), Gruppe **ANGEBOTENE SCHLÜSSEL** unter **Schlüssel & Zertifikate**, **Schlüssel übernehmen** auch im Verfassen-Fenster (M17).
- Einstellung **Schlüssel aus Mails**: *Nachfragen*, *Automatisch übernehmen* oder *Nie* (M17).
- **Betreff verschlüsseln** (Vorgabe an): Verschlüsselte Mails tragen außen nur „[...]“ als Betreff, der echte steht im verschlüsselten Teil (RFC 9788, OpenPGP und S/MIME) (M17).
- Verschlüsselt an mehrere Empfänger legt Franko deren Schlüssel mit in die Mail (Autocrypt-Gossip), damit alle einander verschlüsselt antworten können (M17).
- An der Identität **Verschlüsselung bevorzugen** und **Verschlüsseln, wenn möglich**: Franko schaltet **Verschlüsseln** selbst ein, wenn für alle Empfänger Schlüssel vorliegen (M17).
- Schlüsselverzeichnisse: Franko sucht OpenPGP-Schlüssel im Web Key Directory, im DNS (DANE, nur mit geprüfter DNSSEC-Signatur), bei keys.openpgp.org und auf Wunsch bei keys.mailvelope.com und keyserver.ubuntu.com (dort nur nach Fingerabdruck); Auswahl in der Gruppe **SCHLÜSSELVERZEICHNISSE** unter **Schlüssel & Zertifikate** (M17).
- **Automatisch suchen** (Vorgabe an): Beim Verfassen sucht Franko Schlüssel für Empfänger ohne Schlüssel, ebenso für neue und importierte Kontakte; Treffer nach Adresse gelten sofort, Treffer nach Fingerabdruck sind Angebote (M17).
- **Schlüssel suchen** im Siegel, wenn der Schlüssel einer Signatur fehlt (M17).
- **Schlüssel regelmäßig aktualisieren** (Vorgabe an): Ablaufdaten und Widerrufe übernommener Schlüssel etwa einmal pro Woche, einzeln und zu zufälligen Zeiten (M17).
- Kontakte zeigen ihre OpenPGP-Schlüssel (Abschnitt **OPENPGP-SCHLÜSSEL** mit **Suchen**, **Importieren …**, **Entfernen**, **Als überprüft markieren**); `contacts.vcf` verweist per `KEY:openpgp4fpr:` darauf, **Mit Schlüsseln exportieren …** bettet sie ein, der Import übernimmt eingebettete Schlüssel (M17).
- **Veröffentlichen …** auf der Karte des eigenen OpenPGP-Schlüssels: bei keys.openpgp.org und im Web Key Directory des Mailanbieters (Web Key Service), auf Wunsch bei keys.mailvelope.com und keyserver.ubuntu.com; Bestätigungsmails zeigen **Adresse bestätigen** bzw. **Veröffentlichung bestätigen**, die Karte den Stand je Ziel, `OpenPGP:` nennt die Fundstelle (M17).
- **WKD-Dateien exportieren** legt die Dateien für das Web Key Directory der eigenen Domain ab, für die erweiterte und die direkte Methode (M17).
- Neue OpenPGP-Schlüssel gelten drei Jahre; **Gültigkeit verlängern …** (1, 2 oder 3 Jahre), Hinweis 30 Tage vor dem Ablauf auf der Karte und im Verfassen-Fenster (M17).
- Widerrufszertifikat beim Erzeugen und Importieren; **Widerrufen …** mit Grund, der Widerruf geht an alle Ziele der Veröffentlichung, ein widerrufener Schlüssel signiert nicht mehr und kommt nicht mehr mit (M17).
- **Adresse hinzufügen**, wenn die Adresse einer Identität im eigenen Schlüssel fehlt; nach Verlängern, Widerrufen und neuer Adresse lädt Franko den Schlüssel von selbst neu hoch (M17).
- **Auf anderes Gerät übertragen …** legt eine Autocrypt Setup Message mit dem privaten Schlüssel in den eigenen Posteingang und zeigt den Setup-Code einmal; auf dem anderen Gerät richtet **Schlüssel einrichten** ihn ein (M17).

### Geändert

- Autocrypt-Schlüssel aus Mails gelten nicht mehr sofort, sondern erst nach **Schlüssel übernehmen** (oder mit *Automatisch übernehmen*); bisher übernommene Schlüssel bleiben gültig (M17).
- Neue Fassungen eines bekannten Schlüssels (verlängert, widerrufen) führt Franko ohne Nachfrage zusammen; Beglaubigungen Dritter und Fotos entfernt es aus fremden Schlüsseln (M17).
- **Schlüssel suchen (WKD)** im Verfassen-Fenster heißt jetzt **Schlüssel suchen** und fragt alle gewählten Schlüsselverzeichnisse (M17).

### Behoben

- HTML-Mails, die breiter sind als die Vorschau (Tabellen mit fester Breite, sehr lange Wörter), werden nicht mehr rechts abgeschnitten: Sie lassen sich waagerecht scrollen – Griff ziehen, **Shift+Mausrad** oder seitlich wischen.
- OpenPGP-Schlüssel, die von anderen beglaubigt sind (etwa von Schlüsselservern), ließen sich nicht importieren (M17).
- Newsletter, die sich für schmale Bildschirme umstellen wollen, zerfielen in einer schmalen Vorschau zu einem leeren Streifen; Franko erkennt das und zeigt sie in ihrer üblichen Breite mit Bildlaufleiste (B7, teilweise).
- Zwei schnell hintereinander ausgelöste Aktionen kamen selten in falscher Reihenfolge im Cache an: Wer eine Mail markierte und gleich danach löschte, fand sie wieder im Ordner; ein sofortiges **Rückgängig** konnte vor der Aktion ankommen, die es aufheben sollte. Aktionen werden jetzt in der Reihenfolge gespeichert, in der sie ausgelöst wurden.

### Sicherheit

- Abhängigkeit `ammonia` auf 4.2.7 angehoben wegen RUSTSEC-2026-0716 (XSS über `<set href>` in MathML); Franko war nicht betroffen, weil es weder `math` noch `set` erlaubt.

## [0.10.2] - 2026-12-21

Franko startet unter Windows auch ohne installiertes „Visual C++ Redistributable“.

### Behoben

- Windows: Franko startete auf Systemen ohne „Visual C++ Redistributable“ nicht („VCRUNTIME140.dll nicht gefunden“); `franko.exe` bringt die Laufzeit jetzt selbst mit.

## [0.10.1] - 2026-12-21

Gemeinsame Ansicht unter **Allgemein** ein- und ausschalten und je Konto wählen; Kontoname nachträglich ändern.

### Hinzugefügt

- Kontoname nachträglich ändern: in **Einstellungen → Konto** mit dem Stift neben dem Namen (F6).
- Je Konto wählbar, ob es unter **Gemeinsam** mitzählt: **Einstellungen → Sonderordner → Mails dieses Kontos auch unter „Gemeinsam“ zeigen** (F5).

### Geändert

- Die gemeinsame Ansicht steht jetzt unter **Einstellungen → Allgemein**: ein Schalter für **Gemeinsam** und darunter die Ordner, die dort erscheinen; bisher lag die Auswahl versteckt bei den Sonderordnern jedes Kontos (F5).

## [0.10.0] - 2026-12-21

Formatiert schreiben wie in einer Textverarbeitung, mit Bildern im Text; Text in der Mail-Ansicht markieren und kopieren; Mail-Fenster mit voller Aktionsleiste.

### Hinzugefügt

- Verfassen im Modus **Formatiert** (M16): Du schreibst direkt in der formatierten Ansicht statt in Markdown – fett, kursiv, unterstrichen, Links (Linkleiste mit **Strg+K**), Überschrift, Listen, Zitat; Markdown-Zeichen wie `**fett**` oder `- ` wandeln sich beim Tippen um.
- Bilder im Text: **Bild einfügen**, Ziehen aus dem Dateimanager oder Einfügen aus der Zwischenablage; Größe am Griff oder mit **Klein**, **Mittel**, **Groß**, **Original**. Beim Senden werden sie verkleinert, gedreht und ohne Metadaten eingebettet.
- Antworten auf HTML-Mails im Modus **Formatiert** zitieren das Original unverändert, mit Tabellen und Bildern; Text-Mails werden wie bisher bearbeitbar zitiert.
- Zwischenablage mit Formatierung: Kopieren als HTML und Text, Einfügen aus Browser und Textverarbeitung behält fett, kursiv, Links und Listen; ein Bild allein wird als Bild eingefügt.
- Formatierte Signaturen im selben Editor, auch mit Bild (etwa einem Logo), unter **Einstellungen → Signaturen**.
- Mail-Fenster: dieselbe Aktionsleiste wie im Hauptfenster, mit **Antworten**, **Allen antworten**, **Weiterleiten** und den eigenen Verschiebe-Knöpfen (auch **Alt+1** … **Alt+9**); sie wirkt auf die Mail im Fenster, was nicht passt, steht im Menü **…**.
- Rechtschreibung unter Linux: Fehlen Wörterbücher oder `libhunspell`, zeigt **Einstellungen → Schreiben → Rechtschreibprüfung** den Installationsbefehl für Arch, Debian/Ubuntu und Fedora mit **Befehl kopieren**; **Erneut suchen** lädt die Prüfung ohne Neustart. Im Verfassen-Fenster führt **Einrichten** dorthin.

### Geändert

- **Anhängen** im Verfassen-Fenster hängt Bilder immer an; ins Fenster gezogene Bilder kommen im Modus **Formatiert** in den Text.
- Entwürfe aus 0.9 in Markdown öffnen sich formatiert und gehen unverändert hinaus.

### Behoben

- Mail-Ansicht: Text lässt sich markieren und kopieren – im Mailtext (HTML und Text), im Kopf, in Details und Quelltext. Ziehen, Doppel- und Dreifachklick, **Strg+C**, Rechtsklick → **Kopieren**; **Strg+A** markiert nach einem Klick in den Text die ganze Mail. Zitate kommen ohne `>`, unter Linux auch in die Primärauswahl.
- Drag & Drop: Der Rahmen in Akzentfarbe um das Ziel war beim Ziehen nicht zu sehen, weil die Hover-Farbe ihn übermalte.
- Formatiert schreiben: Fett, kursiv und unterstrichen für einen Teil eines Worts waren im Editor nicht zu sehen (oder galten fürs ganze Wort); die Mail selbst war richtig formatiert.
- Ordnerleiste: Die Einträge liefen unter der Bildlaufleiste durch und ragten rechts darüber hinaus; jetzt enden sie davor, zu lange Namen werden abgeschnitten.

## [0.9.2] - 2026-12-18

Fehler und Wünsche nach 0.9.1: HTML-Vorschau, Löschen, Drag & Drop, Auswahlfarbe, Konto als gelesen markieren.

### Hinzugefügt

- Rechtsklick auf ein Konto: **Alle als gelesen markieren** für alle Ordner des Kontos auf einmal, mit **Rückgängig**.
- **Über Franko**: Der Reiter **Info** nennt oben Version, Build und Commit.

### Geändert

- Drag & Drop: Die Anzeige der gezogenen Mails hängt unter dem Mauszeiger, das Ziel bekommt einen kräftigen Rahmen in der Akzentfarbe.
- Auswahlfarbe im hellen Schema etwas dunkler (`#D5EAEB` statt `#E1F0F0`), auch auf der Website; Datum, Größe und Ordner in ausgewählten Listenzeilen in Sekundärfarbe, damit der Kontrast reicht.
- Der ganze Kopf der Ordnerleiste (wo „Franko“ steht) verschiebt und maximiert das Fenster, nicht nur Logo und Schriftzug.
- **Hilfe**, **Tastenkürzel** und **Über Franko** stehen nicht mehr im Menü **…** der Aktionsleiste, sondern nur noch in den Einstellungen; **F1** öffnet weiter die Hilfe.
- **Alle als gelesen markieren** an einem Ordner lässt sich rückgängig machen.

### Behoben

- HTML-Mails in der Vorschau schrumpften zu einem schmalen, unten abgeschnittenen Streifen, sobald ein anderes Fenster aufging (z. B. die Einstellungen).
- Beim Löschen, Archivieren, Verschieben oder Spam war schon die nächste Mail ausgewählt, während die alte noch in der Liste stand; jetzt verschwindet sie im selben Moment.

## [0.9.1] - 2026-12-17

Kleine Verbesserungen an Einstellungsfenster und Aktionsleiste.

### Hinzugefügt

- **Hilfe** und **Über Franko** auch in den Einstellungen: unten in der Navigation, unter den Konten.

### Geändert

- Das Einstellungsfenster öffnet größer (1000 × 700 statt 760 × 520), damit keine Seite seitlich abgeschnitten wird; jede Seite nutzt die volle Breite des Fensters.

### Behoben

- Das Menü **…** der Aktionsleiste öffnet direkt unter seinem Knopf statt weiter rechts, wenn das Fenster breit ist.

## [0.9.0] - 2026-12-17

Erste veröffentlichte Version: alle für 1.0 geplanten Funktionen, noch ohne die Prüfung auf frischen Systemen. Rückmeldungen gern als [Issue](https://github.com/rellit/franko/issues).

### Hinzugefügt

#### M15 Release (17.12.2026)

- Release-Workflow für Tags `v*`: Windows x64 und ARM64 (MSI und ZIP), Linux x86_64 und aarch64 (AppImage und tar.gz), macOS Universal (`.dmg`, unsigniert), `SHA256SUMS` über alle Dateien.
- Paketdateien unter `packaging/`: Linux-Starter und AppStream-Metainfo, AUR-Paket `franko-bin`, winget-Manifeste für `rellit.Franko`, Programmsymbole für alle Systeme (`cargo xtask icons`).
- Installationsanleitung mit den echten Paketnamen; Leistungsmessung in `docs/plan/LEISTUNG.md`.
- **Nach Updates suchen** (Einstellungen → Allgemein): Hinweis in der Statusleiste, wenn eine neue Version erschienen ist; Franko lädt nichts selbst herunter.
- Programmsymbol in `franko.exe` und in allen Fenstern, Wayland-App-ID `franko`; Windows-Benachrichtigungen erscheinen als „Franko“.

#### M12 S/MIME & OpenPGP (17.12.2026)

- Signaturen prüfen mit Siegel im Mailkopf (gültig, unbekannt/neu, ungültig), Details mit Fingerabdruck bzw. Zertifikat; manipulierte Mails zeigen den Inhalt mit Warnung.
- Verschlüsselte Mails lesen (PGP/MIME, Inline-PGP, S/MIME); der Klartext bleibt im Arbeitsspeicher, nie in Cache, Suche oder Protokoll.
- **Signieren** und **Verschlüsseln** im Verfassen-Fenster, Verfahren und Standard je Identität; fehlende Empfängerschlüssel am Chip markiert, Suche per Web Key Directory, **Nur signieren**; nie ein stiller Versand im Klartext.
- Einstellungsseite **Schlüssel & Zertifikate**: OpenPGP-Schlüssel erzeugen, Schlüssel und PKCS#12 importieren, exportieren und sichern, Vertrauen (Fingerabdruck überprüft, Zertifikat vertrauen), Autocrypt.
- Entwürfe vertraulicher Mails liegen lokal und auf dem Server nur verschlüsselt.

#### M13 Einrichten-Komfort (17.12.2026)

- Kontoeinrichtung findet die Server selbst (Autoconfig des Anbieters, Thunderbird-Datenbank, DNS-SRV, MX, Vermutung) und zeigt, woher der Vorschlag stammt.
- Anmeldung per OAuth2 im System-Browser (PKCE), Tokens im Schlüsselbund; Client-Zertifikate (PKCS#12, PEM).
- **Server ändern …** und **Konto entfernen** auf der Kontoseite.

#### M14 Desktop & Einstellungen (17.12.2026)

- Layout-Varianten: Ordnerleiste links, rechts oder ausgeblendet; Liste und Vorschau nebeneinander, untereinander oder nur Liste; ein- oder zweizeilige Listenzeilen; Dichte; ziehbare Breiten.
- Symbol im Infobereich mit Zahl der ungelesenen Mails, Schließen optional in den Infobereich.
- Benachrichtigungen für neue Mails, je Konto abschaltbar; Klick öffnet die Mail.
- Einstellungsfenster vollständig, darunter **Allgemein** und **Erweitert** (Cache leeren, Protokoll, Speicherorte).
- Dialog **Über Franko** mit Version, Commit, Diagnose und durchsuchbarer Lizenzliste; Hilfe-Menü und F1 öffnen die passende Seite der Anwenderhilfe.

#### M11 Signaturen & Rechtschreibung (17.12.2026)

- Identitäten je Konto mit eigenen Signaturen.
- Rechtschreibprüfung mit den Wörterbüchern des Systems unter Windows, macOS und Linux; Benutzerwörterbuch in den Einstellungen.

#### Oberfläche und Fenster (16.12.2026)

- Oberfläche auf Deutsch und Englisch, Sprache wie das System oder fest gewählt (ADR 0013).
- Eigene Fensterleiste oder die des Systems (ADR 0014), Statusleiste, Kontofarben.
- Kleines Adressbuch (vCard) für Namen und Adressen, unter Linux zusätzlich die Adressbücher des Systems (ADR 0015).
- Anwenderhilfe auf Englisch mit Sprachumschalter.

#### M10 Versand & Verfassen (16.12.2026)

- Schreiben, Antworten, Allen antworten, Weiterleiten; Text oder Markdown, versendet als Text und HTML.
- Adress-Chips mit Vervollständigung, Anhänge, Prüfungen vor dem Senden.
- Entwürfe automatisch gesichert, Postausgang mit eigenem SMTP-Client (ADR 0010), Kopie in Gesendet.

#### M09 Suche (16.12.2026)

- Volltextsuche im lokalen Cache (SQLite FTS5) und am Server, Suchfeld mit Bereich und Filter-Chips.

#### M08 Aktionen (16.12.2026)

- Verschieben, Kopieren, Löschen, Spam und Kein Spam; eigene Verschiebe-Knöpfe mit Symbol und Ziel in der Aktionsleiste; Ordneraktionen.
- Drag & Drop, Mehrfachauswahl, Tastenkürzel; Rückgängig statt Bestätigungsdialog.

#### M07 Sonderordner-Rollen (16.12.2026)

- Rollen (Gesendet, Entwürfe, Papierkorb, Archiv, Spam) mit mehreren Quellordnern und einem Standardordner, gemeinsamer Posteingang, Einstellungsseite **Sonderordner**.

#### M06 Threads (16.12.2026)

- Konversationen in Liste und Vorschau.

#### M05 HTML & externe Inhalte (16.12.2026)

- HTML-Mails bereinigt und ohne JavaScript dargestellt (Blitz, ADR 0002).
- Externe Bilder nur nach Freigabe, geladen ohne Cookies und Referrer.

#### M04 Lesen (16.12.2026)

- Ordnerbaum, virtualisierte Liste (flüssig mit 100.000 Mails), Sortieren und Filtern.
- Vorschau für Text-Mails, Anhänge, Quelltext, Mail im eigenen Fenster, Einstellungen → **Lesen**.

#### M03 Sync & Cache (15.12.2026)

- SQLite-Cache und Sync-Engine je Konto (ADR 0011), Push per IDLE, Ungelesen-Zähler, Start ohne Netz aus dem Cache.

#### M02 Konten & Verbindung (15.12.2026)

- Assistent **Konto hinzufügen** mit Verbindungstest für IMAP und SMTP: TLS, STARTTLS, SASL PLAIN, LOGIN und SCRAM.
- Zertifikatsdialog mit Pinning, Passwörter im Schlüsselbund des Systems.

#### M01 Spikes (15.12.2026)

- Architekturentscheidungen zu HTML-Engine, IMAP-Schicht, Liste, Drag & Drop, Editor, Rechtschreibung und Kryptografie (ADR 0002 bis 0009).

#### M00 Fundament (15.12.2026)

- Workspace mit Rust und Iced, Hauptfenster mit drei Bereichen, Theme aus Design-Tokens (hell und dunkel).
- CI auf Windows, Linux und macOS; Lizenzprüfung mit `cargo deny` und Lizenzliste mit `cargo about`; Anwenderhilfe auf GitHub Pages.
