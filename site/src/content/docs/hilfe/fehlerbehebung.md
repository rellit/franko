---
title: Fehlerbehebung
description: Lösungen für häufige Probleme mit Verbindung, Anmeldung, Synchronisation und Darstellung.
sidebar:
  order: 1
---

## Installation und Start

### Windows blockiert Franko

Unsere Windows-Pakete sind nicht signiert. Windows warnt deshalb beim Start oder blockiert Franko, wenn Smart App Control aktiv ist. Was du tun kannst, steht unter [Installation](../../erste-schritte/installation/#warum-warnt-windows-vor-franko).

## Verbindung und Anmeldung

### „Server nicht gefunden“

Der Servername ist falsch geschrieben, oder dein Rechner hat keine Internetverbindung. Prüfe die Adresse in **Einstellungen → Konten →** Konto **→ Server** und vergleiche sie mit den Angaben deines Anbieters.

### „Keine Verbindung“ oder „Zeitüberschreitung“

Meist passt der **Port** nicht zur **Verschlüsselung** (993/TLS bzw. 143/STARTTLS für IMAP, 465/TLS bzw. 587/STARTTLS für SMTP), oder eine Firewall blockiert den Port. In Firmennetzen sind manchmal nur bestimmte Ports offen – frag deine IT.

### „Server bietet kein STARTTLS an“

Du hast STARTTLS gewählt, aber der Server unterstützt es nicht. Franko bricht dann absichtlich ab, statt dein Passwort unverschlüsselt zu senden. Versuche **TLS** auf Port 993 bzw. 465.

### „Anmeldung abgelehnt“

- Stimmen Benutzername (oft die vollständige Adresse) und Passwort?
- Ist bei deinem Anbieter die **Zwei-Faktor-Anmeldung** aktiv? Dann brauchst du ein [App-Passwort](../../erste-schritte/konto-einrichten/#app-passwörter).
- Muss IMAP-Zugriff erst in den Einstellungen des Anbieters freigeschaltet werden? Bei manchen Anbietern ist er anfangs aus.
- Hast du das Passwort kürzlich geändert? Lehnt der Server die Anmeldung im laufenden Betrieb ab, steht in der Ordnerleiste unter dem Konto **Anmeldung abgelehnt** mit dem Knopf **Passwort eingeben**. Gib dort das aktuelle Passwort ein; Franko speichert es im Schlüsselbund und verbindet sich sofort neu. Bis dahin versucht Franko es nicht weiter, damit der Server dein Konto nicht wegen zu vieler Fehlversuche sperrt.

### „Anmeldung im Browser nötig“

Das Konto meldet sich per [OAuth2](../../erste-schritte/konto-einrichten/#anmeldung-im-browser-oauth2) an, und die Freigabe ist abgelaufen oder wurde beim Anbieter widerrufen. Klicke unter dem Konto auf **Neu anmelden …** und im Assistenten auf **Im Browser anmelden**, dann auf **Fertig**.

### „Zugangsdaten nicht lesbar“

Franko konnte Passwort, Token oder Client-Zertifikat nicht laden – meist ist der Schlüsselbund gesperrt, oder die Zertifikatsdatei wurde verschoben oder gelöscht. Der Grund steht in der Statusleiste. Entsperre den Schlüsselbund bzw. wähle über **Server ändern …** auf der Kontoseite die Zertifikatsdatei neu aus.

### Zertifikatswarnung

Siehe [Zertifikatswarnungen](../../sicherheit/anmeldung-und-zertifikate/#zertifikatswarnungen). Taucht die Warnung plötzlich bei einem Server auf, der bisher funktioniert hat, und du findest keine Erklärung (etwa ein angekündigter Zertifikatswechsel), dann klicke auf **Abbrechen** und frag deinen Anbieter.

### Franko fragt bei jedem Start nach dem Passwort

Franko findet keinen Schlüsselbund und öffnet deshalb das Fenster **Kein Schlüsselbund verfügbar**. Unter dem Hinweistext steht der Grund, den das System gemeldet hat. Unter Linux: Prüfe, ob GNOME Keyring oder KWallet läuft und entsperrt ist. Auf allen Systemen: Erlaube Franko den Zugriff, wenn das System danach fragt.

## Synchronisation

### Unter dem Konto steht „Offline“

Franko erreicht den Server gerade nicht – etwa weil das Netz weg ist oder der Server neu startet. Du kannst trotzdem weiterarbeiten: Ordner, Zähler und alle bereits geladenen Mails kommen aus dem lokalen Cache, auch direkt nach dem Start ohne Netz.

Franko versucht es von selbst erneut, zuerst nach wenigen Sekunden, dann in wachsenden Abständen bis höchstens alle fünf Minuten. Sobald die Verbindung steht, verschwindet der Hinweis, und Franko holt nach, was in der Zwischenzeit passiert ist. Bleibt der Hinweis lange stehen, prüfe deine Internetverbindung und die Punkte unter [Verbindung und Anmeldung](#verbindung-und-anmeldung).

### Unter dem Konto steht „Zertifikat nicht vertrauenswürdig“

Der Server zeigt ein anderes Zertifikat als beim Einrichten, und das System kann es nicht bestätigen. Franko verbindet sich dann nicht – siehe [Zertifikatswarnung](#zertifikatswarnung).

### Neue Mails erscheinen verzögert

Franko erhält neue Mails im Posteingang sofort per Push. Für andere Ordner fragt es regelmäßig nach (Standard: alle 5 Minuten), sofern der Server keinen Push für alle Ordner anbietet. Sofort geht es mit dem Symbol **Senden und empfangen** neben der Zahl der Nachrichten oder mit **F5**. Das Intervall stellst du unter **Einstellungen → Konten →** Konto **→ Synchronisation** ein. Steht dort **Verbindungen: 1**, gibt es keinen Push, und auch der Posteingang wird nur im Intervall abgefragt.

### Ein Ordner fehlt

Franko zeigt standardmäßig nur **abonnierte** Ordner. Rechtsklick auf das Konto → **Alle Ordner anzeigen**, dann den Ordner abonnieren. Sind mehrere betroffen, steht unter **Einstellungen → Konten →** Konto ein Hinweis mit dem Knopf **Alle abonnieren**. Das Abo speichert der Server; andere Mailprogramme sehen es auch. Einen nicht abonnierten Ordner aktualisiert Franko nur, wenn du ihn öffnest. Ist der Ordner einer Rolle zugeordnet, steht er nicht noch einmal im Baum, sondern in der Rolle.

### Mails fehlen oder sind doppelt

1. Prüfe die [Sonderordner](../../ordnen/sonderordner/): Sind die richtigen Ordner zugeordnet?
2. Doppelte gesendete Mails: Dein Server legt selbst eine Kopie ab. Schalte **Kopie in Gesendet ablegen** im Konto ab.
3. Hilft nichts, leere den Cache des Kontos unter **Einstellungen → Erweitert → Cache leeren**. Franko lädt alles neu vom Server.

### „Zu viele Verbindungen“

Manche Anbieter begrenzen die Zahl gleichzeitiger Verbindungen pro Postfach – auch über alle deine Geräte hinweg. Franko nutzt pro Konto höchstens zwei: eine für Push, eine zum Abgleichen. Schließe Mailprogramme, die du nicht brauchst, oder stelle unter **Synchronisation** die Zahl der Verbindungen auf 1 (dann ohne Push).

## Darstellung

### Franko läuft langsam auf einer virtuellen Maschine

Kann Franko die Grafik beim Start nicht einrichten, startet es sich einmal selbst neu und zeichnet dann ohne Grafikkarte. Das ist langsamer, aber alles funktioniert. Abhilfe schafft meist ein aktueller Grafiktreiber oder die 3D-Beschleunigung der virtuellen Maschine.

### Eine HTML-Mail sieht falsch aus

Franko zeigt HTML ohne Skripte und mit einer eigenen, schlanken Darstellung. Bei aufwendigen Newslettern weicht das manchmal von einem Browser ab. Versuche **Als Text anzeigen** im Menü **…** des Mailkopfs oder sieh dir die Mail mit **Quelltext anzeigen** an. Hilft dir ein Beispiel, das wir verbessern können? [Melde es](https://github.com/rellit/franko/issues) – ohne persönliche Daten.

### Bilder fehlen

Das ist Absicht: siehe [Bilder und Datenschutz](../../lesen/bilder-und-datenschutz/).

### Rechtschreibprüfung markiert nichts

Für die gewählte Sprache ist kein Wörterbuch installiert. Unter Linux zeigt **Einstellungen → Schreiben → Rechtschreibprüfung**, was fehlt, mit dem Befehl zum Installieren; danach **Erneut suchen**. Siehe auch [Wörterbücher installieren](../../schreiben/rechtschreibung/#wörterbücher-installieren).

## Einen Fehler melden

1. Öffne den **Über Franko**-Dialog und klicke auf **Diagnose kopieren**. Das kopiert Version, Plattform und Grafiksystem.
2. Beschreibe auf [GitHub](https://github.com/rellit/franko/issues), was du getan hast, was du erwartet hast und was passiert ist, und füge die Diagnose ein.
3. Hilft ein Protokoll, findest du es über **Einstellungen → Erweitert → Protokollordner öffnen**. Es enthält keine Passwörter und keine Mailinhalte, aber Server- und Ordnernamen. Prüfe es vor dem Hochladen.
