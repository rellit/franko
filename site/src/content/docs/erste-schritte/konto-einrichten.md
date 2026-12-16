---
title: Konto einrichten
description: Ein E-Mail-Konto in Franko hinzufügen – automatisch per Adresse und Passwort oder mit manuellen Serverangaben.
sidebar:
  order: 2
---

Beim ersten Start öffnet Franko den Assistenten **Konto hinzufügen**. Weitere Konten fügst du später mit dem **+** unten in der Ordnerleiste oder über **Einstellungen → Konten → Konto hinzufügen** hinzu.

## Was du brauchst

- deine E-Mail-Adresse und dein Passwort, oder
- bei Anbietern mit Zwei-Faktor-Anmeldung meist ein **App-Passwort** (siehe [unten](#app-passwörter)), oder
- bei Anbietern mit Browser-Anmeldung (OAuth2) nur deinen Browser.

Franko unterstützt in Version 1 ausschließlich **IMAP** zum Empfangen und **SMTP** zum Senden. Postfächer, die nur über POP3, Exchange (EWS) oder eine eigene Programmierschnittstelle erreichbar sind, lassen sich nicht einbinden.

## Automatisch einrichten

1. Gib deinen **Namen** (so sehen ihn Empfänger), deine **E-Mail-Adresse** und dein **Passwort** ein und klicke auf **Weiter**.
2. Franko sucht die passenden Servereinstellungen. Dazu fragt es nacheinander:
   - die Konfigurationsdatei deines Anbieters (das Verfahren, das auch Thunderbird nutzt),
   - die öffentliche Anbieter-Datenbank von Thunderbird,
   - die DNS-Einträge deiner Domain,
   - und zuletzt übliche Servernamen wie `imap.beispiel.de`.
3. Franko zeigt das Ergebnis an. Prüfe Server, Ports und Verschlüsselung und klicke auf **Verbindung testen**.
4. Ist der Test erfolgreich, klicke auf **Fertig**. Franko lädt nun die Ordnerliste und beginnt mit dem Abgleich.

Das Ergebnis der Suche ist immer ein **Vorschlag**: Du kannst jedes Feld ändern, bevor du speicherst. Kam ein Vorschlag nur über eine unverschlüsselte Verbindung, markiert Franko ihn als unsicher.

## Manuell einrichten

Klicke im Assistenten jederzeit auf **Manuell einrichten**. Die Angaben findest du in der Hilfe deines Anbieters. Der Assistent hat drei Abschnitte:

1. **Absender:** Name, E-Mail-Adresse und Passwort.
2. **Posteingang (IMAP):** Server, Port, Verschlüsselung (**TLS**, **STARTTLS** oder **Keine Verschlüsselung**), Benutzername und Anmeldung.
3. **Postausgang (SMTP):** dieselben Felder. Hat der Postausgang ein eigenes Passwort, wähle **Gleiches Passwort wie für den Posteingang** ab und trag es darunter ein.

Wechselst du die Verschlüsselung, passt Franko den Port an, solange du noch den üblichen Port stehen hast. Als Benutzernamen übernimmt Franko deine E-Mail-Adresse, bis du ihn selbst änderst.

| Feld | Typische Werte |
| --- | --- |
| IMAP-Server | `imap.beispiel.de` |
| IMAP-Port und Verschlüsselung | 993 mit **TLS** (empfohlen) oder 143 mit **STARTTLS** |
| SMTP-Server | `smtp.beispiel.de` |
| SMTP-Port und Verschlüsselung | 465 mit **TLS** (empfohlen) oder 587 mit **STARTTLS** |
| Benutzername | meist die vollständige E-Mail-Adresse |
| Anmeldeverfahren | **Automatisch** (Franko wählt das sicherste, das der Server anbietet) |

Mehr zu Verschlüsselung und Anmeldeverfahren steht unter [Anmeldung und Zertifikate](../../sicherheit/anmeldung-und-zertifikate/).

### Verbindung testen und speichern

**Verbindung testen** prüft Posteingang und Postausgang gleichzeitig. Unter jedem Abschnitt steht danach das Ergebnis, zum Beispiel „Verbunden · TLS 1.3 · Anmeldung mit SCRAM-SHA-256“, oder der Grund, warum es nicht geklappt hat: Server nicht gefunden, keine Verbindung, Zeitüberschreitung, kein STARTTLS, Zertifikat nicht vertrauenswürdig oder Anmeldung abgelehnt. Was dann hilft, steht unter [Fehlerbehebung](../../hilfe/fehlerbehebung/#verbindung-und-anmeldung).

Legt ein Server ein Zertifikat vor, das dein System nicht kennt, öffnet Franko den [Zertifikatsdialog](../../sicherheit/anmeldung-und-zertifikate/#zertifikatswarnungen).

**Fertig** speichert das Konto. Fehlt noch etwas, nennt Franko es unter dem Formular. Die Passwörter landen im Schlüsselbund deines Systems, die übrigen Angaben in der Einstellungsdatei.

:::caution[Unverschlüsselt]
Die Option **Keine Verschlüsselung** ist nur für Sonderfälle gedacht, etwa eine lokale Bridge auf deinem eigenen Rechner. Franko zeigt dann eine Warnung. Erst wenn du **Ich habe die Warnung verstanden** ankreuzt, testet oder speichert Franko so eine Verbindung.
:::

## App-Passwörter

Viele Anbieter lassen bei eingeschalteter Zwei-Faktor-Anmeldung keine Anmeldung mit dem normalen Passwort über IMAP zu. Erzeuge dann in den Sicherheitseinstellungen deines Anbieters ein **App-Passwort** (manchmal „Anwendungspasswort“ oder „Gerätepasswort“) und trage es in Franko statt deines normalen Passworts ein.

## Anmeldung im Browser (OAuth2)

Bietet dein Anbieter die Anmeldung per OAuth2 an, öffnet Franko deinen Browser. Melde dich dort wie gewohnt an und erlaube den Zugriff. Danach kehrt Franko automatisch zurück. Franko sieht dein Passwort dabei nie; es erhält nur einen Zugangsschlüssel (Token), den es im Schlüsselbund speichert und selbstständig erneuert.

## Nach dem Einrichten

- **Kontofarbe und Name:** In den **Einstellungen** links unter **KONTEN** beim Konto auf **Konto**: Unter **Kontofarbe** wählst du eine von acht Farben, dazu kommt der Anzeigename. Die Farbe erscheint als Streifen in der Liste und als Punkt im Ordnerbaum.
- **Sonderordner prüfen:** Franko ordnet Posteingang, Gesendet, Entwürfe, Archiv, Spam und Papierkorb automatisch zu. Wenn dein Server mehrere Ordner für dasselbe hat, lohnt ein Blick in [Sonderordner](../../ordnen/sonderordner/).
- **Absender und Signatur:** siehe [Identitäten und Signaturen](../../schreiben/identitaeten-und-signaturen/).
- **Synchronisation:** Wie viel Franko vorab herunterlädt, stellst du unter [Einstellungen → Konten → Synchronisation](../../referenz/einstellungen/#konten) ein.

## Konto entfernen

**Einstellungen → Konten**, Konto auswählen, **Konto entfernen**. Franko löscht dabei den lokalen Cache und die gespeicherten Zugangsdaten dieses Kontos. Die Mails auf dem Server bleiben unberührt.
