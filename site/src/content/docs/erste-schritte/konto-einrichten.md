---
title: Konto einrichten
description: Ein E-Mail-Konto in Franko hinzufügen – automatisch per Adresse und Passwort oder mit manuellen Serverangaben.
sidebar:
  order: 2
---

Beim ersten Start öffnet Franko den Assistenten **Konto hinzufügen**. Weitere Konten fügst du später über **Einstellungen → Konten → Konto hinzufügen** hinzu.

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

Klicke im Assistenten jederzeit auf **Manuell einrichten**. Die Angaben findest du in der Hilfe deines Anbieters.

| Feld | Typische Werte |
| --- | --- |
| IMAP-Server | `imap.beispiel.de` |
| IMAP-Port und Verschlüsselung | 993 mit **TLS** (empfohlen) oder 143 mit **STARTTLS** |
| SMTP-Server | `smtp.beispiel.de` |
| SMTP-Port und Verschlüsselung | 465 mit **TLS** (empfohlen) oder 587 mit **STARTTLS** |
| Benutzername | meist die vollständige E-Mail-Adresse |
| Anmeldeverfahren | **Automatisch** (Franko wählt das sicherste, das der Server anbietet) |

Mehr zu Verschlüsselung und Anmeldeverfahren steht unter [Anmeldung und Zertifikate](../../sicherheit/anmeldung-und-zertifikate/).

:::caution[Unverschlüsselt]
Die Option **Keine Verschlüsselung** ist nur für Sonderfälle gedacht, etwa eine lokale Bridge auf deinem eigenen Rechner. Franko warnt dich, bevor es so eine Verbindung speichert.
:::

## App-Passwörter

Viele Anbieter lassen bei eingeschalteter Zwei-Faktor-Anmeldung keine Anmeldung mit dem normalen Passwort über IMAP zu. Erzeuge dann in den Sicherheitseinstellungen deines Anbieters ein **App-Passwort** (manchmal „Anwendungspasswort“ oder „Gerätepasswort“) und trage es in Franko statt deines normalen Passworts ein.

## Anmeldung im Browser (OAuth2)

Bietet dein Anbieter die Anmeldung per OAuth2 an, öffnet Franko deinen Browser. Melde dich dort wie gewohnt an und erlaube den Zugriff. Danach kehrt Franko automatisch zurück. Franko sieht dein Passwort dabei nie; es erhält nur einen Zugangsschlüssel (Token), den es im Schlüsselbund speichert und selbstständig erneuert.

## Nach dem Einrichten

- **Kontofarbe und Name:** Unter **Einstellungen → Konten** gibst du jedem Konto einen Anzeigenamen und eine Farbe. Die Farbe erscheint als Streifen in der Liste und als Punkt im Ordnerbaum.
- **Sonderordner prüfen:** Franko ordnet Posteingang, Gesendet, Entwürfe, Archiv, Spam und Papierkorb automatisch zu. Wenn dein Server mehrere Ordner für dasselbe hat, lohnt ein Blick in [Sonderordner](../../ordnen/sonderordner/).
- **Absender und Signatur:** siehe [Identitäten und Signaturen](../../schreiben/identitaeten-und-signaturen/).
- **Synchronisation:** Wie viel Franko vorab herunterlädt, stellst du unter [Einstellungen → Konten → Synchronisation](../../referenz/einstellungen/#konten) ein.

## Konto entfernen

**Einstellungen → Konten**, Konto auswählen, **Konto entfernen**. Franko löscht dabei den lokalen Cache und die gespeicherten Zugangsdaten dieses Kontos. Die Mails auf dem Server bleiben unberührt.
