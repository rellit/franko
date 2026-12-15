---
title: Fehlerbehebung
description: Lösungen für häufige Probleme mit Verbindung, Anmeldung, Synchronisation und Darstellung.
sidebar:
  order: 1
---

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
- Hast du das Passwort kürzlich geändert? Gib es unter **Server → Passwort** neu ein.

### Zertifikatswarnung

Siehe [Zertifikatswarnungen](../../sicherheit/anmeldung-und-zertifikate/#zertifikatswarnungen). Taucht die Warnung plötzlich bei einem Server auf, der bisher funktioniert hat, und du findest keine Erklärung (etwa ein angekündigter Zertifikatswechsel), dann klicke auf **Abbrechen** und frag deinen Anbieter.

### Franko fragt bei jedem Start nach dem Passwort

Franko findet keinen Schlüsselbund und öffnet deshalb das Fenster **Kein Schlüsselbund verfügbar**. Unter dem Hinweistext steht der Grund, den das System gemeldet hat. Unter Linux: Prüfe, ob GNOME Keyring oder KWallet läuft und entsperrt ist. Auf allen Systemen: Erlaube Franko den Zugriff, wenn das System danach fragt.

## Synchronisation

### Neue Mails erscheinen verzögert

Franko erhält neue Mails im Posteingang sofort per Push. Für andere Ordner fragt es regelmäßig nach, sofern der Server keinen Push für alle Ordner anbietet. Das Intervall stellst du unter **Einstellungen → Konten →** Konto **→ Synchronisation** ein.

### Ein Ordner fehlt

Franko zeigt standardmäßig nur **abonnierte** Ordner. Rechtsklick auf das Konto → **Alle Ordner anzeigen**, dann den Ordner abonnieren. Ist der Ordner einer Rolle zugeordnet, steht er nicht noch einmal im Baum, sondern in der Rolle.

### Mails fehlen oder sind doppelt

1. Prüfe die [Sonderordner](../../ordnen/sonderordner/): Sind die richtigen Ordner zugeordnet?
2. Doppelte gesendete Mails: Dein Server legt selbst eine Kopie ab. Schalte **Kopie in Gesendet ablegen** im Konto ab.
3. Hilft nichts, leere den Cache des Kontos unter **Einstellungen → Erweitert → Cache leeren**. Franko lädt alles neu vom Server.

### „Zu viele Verbindungen“

Manche Anbieter begrenzen die Zahl gleichzeitiger Verbindungen pro Postfach – auch über alle deine Geräte hinweg. Franko nutzt pro Konto nur wenige. Schließe Mailprogramme, die du nicht brauchst, oder verringere unter **Synchronisation** die Zahl der Verbindungen.

## Darstellung

### Eine HTML-Mail sieht falsch aus

Franko zeigt HTML ohne Skripte und mit einer eigenen, schlanken Darstellung. Bei aufwendigen Newslettern weicht das manchmal von einem Browser ab. Versuche den Umschalter **Text** im Mailkopf oder öffne die Mail über **Quelltext**. Hilft dir ein Beispiel, das wir verbessern können? [Melde es](https://github.com/rellit/franko/issues) – ohne persönliche Daten.

### Bilder fehlen

Das ist Absicht: siehe [Bilder und Datenschutz](../../lesen/bilder-und-datenschutz/).

### Rechtschreibprüfung markiert nichts

Für die gewählte Sprache ist kein Wörterbuch installiert. Siehe [Wörterbücher installieren](../../schreiben/rechtschreibung/#wörterbücher-installieren).

## Einen Fehler melden

1. Öffne den **Über Franko**-Dialog und klicke auf **Diagnose kopieren**. Das kopiert Version, Plattform und Grafiksystem.
2. Beschreibe auf [GitHub](https://github.com/rellit/franko/issues), was du getan hast, was du erwartet hast und was passiert ist, und füge die Diagnose ein.
3. Hilft ein Protokoll, findest du es über **Einstellungen → Erweitert → Protokollordner öffnen**. Es enthält keine Passwörter und keine Mailinhalte, aber Server- und Ordnernamen. Prüfe es vor dem Hochladen.
