---
title: Häufige Fragen
description: Antworten auf häufige Fragen zu Franko.
sidebar:
  order: 2
---

### Kostet Franko etwas?

Nein. Franko ist freie Software unter der MIT-Lizenz. Du darfst es kostenlos nutzen, weitergeben und verändern.

### Funktioniert Franko mit Gmail, Outlook.com, GMX, Web.de …?

Mit jedem Anbieter, der **IMAP** und **SMTP** anbietet – das sind fast alle. Bei großen Anbietern brauchst du je nach Kontoeinstellung ein App-Passwort oder meldest dich per OAuth2 im Browser an. Für Gmail ist ein App-Passwort nötig, Franko führt dich hin: [Gmail und Google Workspace](../../erste-schritte/konto-einrichten/#gmail-und-google-workspace). Funktionen, die nur über eigene Schnittstellen eines Anbieters laufen (z. B. Gmail-Labels als Labels, Exchange-Kalender), unterstützt Franko nicht.

### Gibt es POP3 oder Exchange?

Nein, Franko 1.0 unterstützt nur IMAP. POP3, Exchange (EWS) und JMAP sind nicht geplant, aber auch nicht ausgeschlossen.

### Hat Franko einen Kalender oder ein Adressbuch?

Einen Kalender nicht: Franko ist bewusst ein Mailprogramm, Kalendereinladungen erscheinen als `.ics`-Anhang, den du mit deinem Kalenderprogramm öffnest. Ein kleines Adressbuch schon: [Kontakte](../../schreiben/kontakte/) mit Name, Adressen und Notiz, importierbar und exportierbar als vCard. Dazu schlägt Franko Adressen aus deinen bisherigen Mails und aus dem Adressbuch deines Systems vor.

### Kann ich Filterregeln anlegen?

In Version 1 nicht. Viele Anbieter bieten Filter auf dem Server an (oft „Regeln“ oder „Sieve“ genannt); die wirken unabhängig vom Mailprogramm. Mit den [Verschiebe-Knöpfen](../../ordnen/verschiebe-knoepfe/) sortierst du von Hand sehr schnell.

### Liest Franko meine Mails mit oder schickt es Daten irgendwohin?

Nein. Franko spricht nur mit deinen Mailservern. Ausnahmen gibt es nur, wenn du sie auslöst: externe Bilder, die du freigibst; die Suche nach Servereinstellungen beim Einrichten; die Schlüsselsuche per WKD; die Prüfung auf neue Versionen (abschaltbar).

### Wo liegen meine Mails?

Auf deinem Mailserver. Franko hält eine Kopie im lokalen Cache, damit es schnell ist und offline funktioniert. Diese Kopie kannst du jederzeit löschen; Franko lädt sie neu.

### Kann ich Franko auf mehreren Rechnern nutzen?

Ja. Weil IMAP alles auf dem Server hält, siehst du überall denselben Stand. Einstellungen wie Verschiebe-Knöpfe oder Sonderordner-Zuordnungen gelten pro Rechner.

### Warum fragt Franko nicht „Wirklich löschen?“

Weil du fast jede Aktion mit **Rückgängig** oder **Strg+Z** zurücknehmen kannst. Nachgefragt wird nur bei endgültigem Löschen und beim Verschieben zwischen Konten.

### Warum warnt Windows beim ersten Start?

Unsere Windows-Pakete sind nicht signiert, und Windows kennt die Dateien noch nicht. Was das bedeutet und was du tun kannst, steht unter [Installation](../../erste-schritte/installation/#warum-warnt-windows-vor-franko).

### Warum warnt macOS beim ersten Start?

Franko ist für macOS noch nicht von Apple signiert. Wie du es trotzdem öffnest, steht unter [Installation](../../erste-schritte/installation/#macos).

### Warum heißt das Programm Franko?

Das erklären wir [hier](../../ueber/name/).
