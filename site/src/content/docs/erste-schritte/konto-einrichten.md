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
2. Franko sucht die passenden Servereinstellungen („Suche die Einstellungen deines Anbieters …“). Dazu fragt es nacheinander, jeweils mit Zeitlimit:
   - die Konfigurationsdatei deines Anbieters (das Verfahren, das auch Thunderbird nutzt),
   - die öffentliche Anbieter-Datenbank von Thunderbird, auch für den Mail-Hoster hinter deiner Domain,
   - die DNS-Einträge deiner Domain,
   - und zuletzt übliche Servernamen wie `imap.beispiel.de`, die es mit einer Test-Verbindung bestätigt.
3. Franko füllt das Formular mit dem Ergebnis und nennt darüber die Quelle, etwa „Gefunden: Einstellungen des Anbieters“ oder „Gefunden: Thunderbird-Datenbank“. Prüfe Server, Ports und Verschlüsselung und klicke auf **Verbindung testen**.
4. Ist der Test erfolgreich, klicke auf **Fertig**. Franko lädt nun die Ordnerliste und beginnt mit dem Abgleich.

Das Ergebnis der Suche ist immer ein **Vorschlag**: Du kannst jedes Feld ändern, bevor du speicherst. Findet Franko nichts, steht dort „Franko hat keine Einstellungen gefunden“ und du trägst die Angaben selbst ein.

:::caution[Unsichere Vorschläge]
Kam die Konfigurationsdatei nur unverschlüsselt (HTTP), weist Franko darauf hin: Sie könnte unterwegs verändert worden sein. Prüfe Server und Ports dann besonders genau. Schlägt die Suche eine Verbindung **ohne Verschlüsselung** vor, übernimmt Franko sie erst, wenn du **Ich habe die Warnung verstanden** ankreuzt.
:::

## Manuell einrichten

Klicke im Assistenten statt auf **Weiter** auf **Manuell einrichten** – auch noch während der Suche. Die Angaben findest du in der Hilfe deines Anbieters. Der Assistent hat drei Abschnitte:

1. **Absender:** Name, E-Mail-Adresse und Passwort.
2. **Posteingang (IMAP):** Server, Port, Verschlüsselung (**TLS**, **STARTTLS** oder **Keine Verschlüsselung**), Benutzername, Anmeldung und **Client-Zertifikat verwenden**.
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

**Fertig** speichert das Konto. Fehlt noch etwas, nennt Franko es unter dem Formular. Passwörter, Zugangsschlüssel (Tokens) und Passphrasen landen im Schlüsselbund deines Systems, die übrigen Angaben in der Einstellungsdatei.

:::caution[Unverschlüsselt]
Die Option **Keine Verschlüsselung** ist nur für Sonderfälle gedacht, etwa eine lokale Bridge auf deinem eigenen Rechner. Franko zeigt dann eine Warnung. Erst wenn du **Ich habe die Warnung verstanden** ankreuzt, testet oder speichert Franko so eine Verbindung.
:::

## App-Passwörter

Viele Anbieter lassen bei eingeschalteter Zwei-Faktor-Anmeldung keine Anmeldung mit dem normalen Passwort über IMAP zu. Erzeuge dann in den Sicherheitseinstellungen deines Anbieters ein **App-Passwort** (manchmal „Anwendungspasswort“ oder „Gerätepasswort“) und trage es in Franko statt deines normalen Passworts ein.

### Gmail und Google Workspace

Google nimmt in Mailprogrammen nicht dein normales Passwort an. Franko erkennt Google-Konten und zeigt unter dem Passwortfeld den Knopf **App-Passwort bei Google erstellen**, ebenso, wenn Google die Anmeldung ablehnt. So geht es:

1. Schalte in deinem Google-Konto die **Bestätigung in zwei Schritten** ein, falls sie noch aus ist.
2. Klicke in Franko auf **App-Passwort bei Google erstellen**. Dein Browser öffnet [myaccount.google.com/apppasswords](https://myaccount.google.com/apppasswords).
3. Vergib einen Namen, etwa „Franko“, und kopiere das angezeigte Passwort. Google zeigt es nur einmal.
4. Trage es in Franko als **Passwort** ein und klicke auf **Verbindung testen**.

Bietet Google die Seite nicht an, liegt das meist an einem Firmen- oder Schulkonto, am erweiterten Sicherheitsprogramm oder daran, dass die Bestätigung in zwei Schritten nur Sicherheitsschlüssel zulässt. Änderst du dein Google-Passwort, werden App-Passwörter ungültig; erstelle dann ein neues.

Labels erscheinen in Franko als Ordner. Fehlt eines, setze in Gmail im Browser unter **Einstellungen → Labels** das Häkchen **In IMAP anzeigen**. **Alle Nachrichten**, **Markiert** und **Wichtig** zeigen Mails, die schon in anderen Ordnern liegen; Franko lädt sie deshalb erst, wenn du sie öffnest.

## Anmeldung im Browser (OAuth2)

Bei OAuth2 meldest du dich im Browser beim Anbieter an. Franko sieht dein Passwort dabei nie; es erhält nur einen Zugangsschlüssel (Token), den es im Schlüsselbund speichert und selbstständig erneuert.

Für OAuth2 muss jedes Mailprogramm beim Anbieter registriert sein. Franko bringt dafür noch keine eigene Registrierung mit. Nennt dein Anbieter OAuth2 in seinen Einstellungen, weist der Assistent darauf hin und schlägt trotzdem die Anmeldung mit Passwort vor – bei großen Anbietern meist mit einem [App-Passwort](#app-passwörter). Hast du selbst eine Registrierung (etwa als Administrator deiner Firma), geht es so:

1. Wähle bei Posteingang und Postausgang unter **Anmeldung** den Eintrag **OAuth2 (Anmeldung im Browser)**. Ein Passwort brauchst du dann nicht.
2. Im Abschnitt **Anmeldung im Browser (OAuth2)** trägst du **Anmeldeseite** und **Token-Adresse** (beide mit `https://`), die **Client-ID**, falls verlangt das **Client-Secret (falls verlangt)** und die **Bereiche (durch Leerzeichen getrennt)** ein.
3. Klicke auf **Im Browser anmelden**. Franko öffnet die Anmeldeseite und wartet bis zu fünf Minuten („Warte auf die Anmeldung im Browser …“). Melde dich an und erlaube den Zugriff; danach steht im Assistenten „Angemeldet.“
4. **Fertig** speichert das Konto und die Tokens.

Läuft die Freigabe ab oder widerrufst du sie beim Anbieter, steht unter dem Konto in der Ordnerleiste „Anmeldung im Browser nötig“. **Neu anmelden …** öffnet den Assistenten, dort meldest du dich mit **Im Browser anmelden** erneut an.

## Nach dem Einrichten

- **Kontofarbe und Name:** In den **Einstellungen** links unter **KONTEN** beim Konto auf **Konto**: Unter **Kontofarbe** wählst du eine von acht Farben. Den Namen des Kontos änderst du mit dem Stift neben der Überschrift; **Enter** übernimmt ihn, **Esc** verwirft. Die Farbe erscheint als Streifen in der Liste und als Punkt im Ordnerbaum.
- **Sonderordner prüfen:** Franko ordnet Posteingang, Gesendet, Entwürfe, Archiv, Spam und Papierkorb automatisch zu. Wenn dein Server mehrere Ordner für dasselbe hat, lohnt ein Blick in [Sonderordner](../../ordnen/sonderordner/).
- **Absender und Signatur:** siehe [Identitäten und Signaturen](../../schreiben/identitaeten-und-signaturen/).
- **Synchronisation:** Wie viel Franko vorab herunterlädt, stellst du unter [Einstellungen → Konten → Synchronisation](../../referenz/einstellungen/#konten) ein.

## Server ändern

In den **Einstellungen** links unter **KONTEN** beim Konto auf **Konto**: Der Abschnitt **SERVER** zeigt Posteingang und Postausgang mit Anmeldeverfahren. **Server ändern …** öffnet den Assistenten mit den Angaben des Kontos. Lässt du ein Passwortfeld leer, bleibt das gespeicherte Passwort. Nach **Fertig** verbindet sich Franko neu; Mails, Ordner und Identitäten bleiben.

## Konto entfernen

Auf derselben Seite unter **SERVER** auf **Konto entfernen** klicken. Franko erklärt, was verschwindet, und entfernt das Konto erst mit **Endgültig entfernen**; **Abbrechen** lässt alles, wie es ist. Franko löscht dabei den lokalen Cache, den Postausgang dieses Kontos, die gespeicherten Passwörter, Tokens und Zertifikat-Passphrasen sowie eine geschützte Kopie des Client-Zertifikats. Die Mails auf dem Server bleiben unberührt.
