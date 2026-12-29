---
title: Einstellungen
description: Überblick über alle Einstellungen von Franko.
sidebar:
  order: 2
---

Die Einstellungen öffnest du mit **Strg+,** (macOS: **Cmd+,**). Änderungen gelten sofort. **F1** in den Einstellungen öffnet die Hilfe zur aktuellen Seite. Unten in der Navigation, unter den Konten, stehen außerdem **Hilfe** (dieselbe Seite wie **F1**) und **Über Franko**.

## Allgemein

- **Gemeinsame Ansicht:** **Konten oben unter „Gemeinsam“ zusammenfassen** (an) und darunter die Ordner, die dort erscheinen: **Posteingang**, **Entwürfe**, **Gesendet**, **Archiv**, **Spam**, **Papierkorb** (anfangs Posteingang, Gesendet und Entwürfe). Ausgeschaltet bleibt die Auswahl erhalten, ist aber gesperrt. **Gemeinsam** erscheint ab zwei Konten; ob ein Konto dazugehört, steht bei seinen Sonderordnern. Siehe [Der gemeinsame Posteingang](../../ordnen/sonderordner/#der-gemeinsame-posteingang).
- **Beim Schließen in den Infobereich minimieren** – Franko läuft weiter, meldet neue Mails und zeigt die Zahl der ungelesenen Mails in den Posteingängen aller Konten auf seinem Symbol. Ein Klick auf das Symbol holt das Fenster zurück, das Menü des Symbols hat **Franko öffnen** und **Beenden**. Gibt es auf deinem System keinen Infobereich (manche Linux-Desktops), steht das unter der Einstellung, und Schließen beendet Franko wie gewohnt.
- **Nach Updates suchen** (Abschnitt **UPDATES**) – beim Start fragt Franko bei GitHub nach der neuesten Version. Ist eine neuere erschienen, steht rechts in der Statusleiste „Franko … ist erschienen“; ein Klick öffnet die Release-Seite im Browser, das ✕ blendet den Hinweis aus. Franko lädt nichts herunter und installiert nichts selbst. Als Flatpak fehlt der Schalter, Updates kommen dann über Flatpak.

## Darstellung

- **Farbschema:** wie das System, hell, dunkel.
- **Sprache:** wie das System, Deutsch, English. „Wie das System“ heißt Deutsch, wenn dein System auf Deutsch eingestellt ist, sonst Englisch. Die Sprache gilt sofort, auch für Datumsangaben und für den Zitatkopf in Antworten.
- **Fensterleiste des Systems verwenden:** aus (Franko zeichnet die Leiste selbst) oder an.
- **Ordnerleiste:** Links, Rechts, Ausgeblendet (**F9** blendet sie aus und wieder ein).
- **Abstand zwischen Konten:** Kein, Mittel, Groß.
- **Liste und Vorschau:** Nebeneinander, Untereinander, Nur Liste.
- **Listenzeilen:** Wie das Layout, Zweizeilig, Einzeilig mit Spalten.
- **Dichte:** Komfortabel, Kompakt.

Siehe [Die Oberfläche](../../erste-schritte/oberflaeche/).

## Kontakte

- Liste deiner Kontakte mit Suche; **Kontakt hinzufügen**, ändern, entfernen.
- **Importieren …** und **Exportieren …** als vCard.
- **Adressbücher des Systems einbeziehen.**

Siehe [Kontakte](../../schreiben/kontakte/).

## Konten

Pro Konto:

- **Name** und **Kontofarbe**. Den Namen änderst du mit dem Stift daneben: **Enter** oder ✓ übernimmt, **Esc** oder ✕ verwirft. Leer lässt er sich nicht übernehmen. Ab zwei Konten stehen daneben die Pfeile **Nach oben** und **Nach unten** für die Reihenfolge der Konten.
- **Ordner** (nur, wenn welche nicht abonniert sind): **Alle abonnieren** oder **Alle Ordner anzeigen**.
- **SERVER:** IMAP und SMTP mit Adresse, Port und Anmeldeverfahren. **Server ändern …** öffnet den Assistenten mit Verschlüsselung, Benutzername, Anmeldung, Client-Zertifikat, OAuth2 und vertrauenswürdigen Zertifikaten; mit **Verbindung testen** prüfst du die Angaben. Siehe [Konto einrichten](../../erste-schritte/konto-einrichten/#server-ändern) und [Anmeldung und Zertifikate](../../sicherheit/anmeldung-und-zertifikate/).
- **Identitäten:** siehe [Identitäten und Signaturen](../../schreiben/identitaeten-und-signaturen/).
- **Synchronisation:**
  - **Inhalte vorab laden:** Zeitraum, für den Franko Mailinhalte vorab herunterlädt (Standard: 30 Tage). Kopfzeilen lädt es immer für alle Mails, Mails über 1 MB erst beim Öffnen.
  - **Abfrageintervall** für Ordner ohne Push (Standard: 5 Minuten).
  - **Verbindungen:** wie viele Verbindungen Franko gleichzeitig zum Server öffnen darf (Standard: 2 – eine hält Push für neue Mails offen, eine gleicht ab). Bei 1 entfällt Push, Franko fragt dann auch den Posteingang im Abfrageintervall ab.
- **Externe Inhalte:** überschreibt die globale Einstellung für dieses Konto.
- **Kopie in Gesendet ablegen:** abschalten, wenn der Server selbst eine Kopie ablegt.
- **Benachrichtigungen:** **Bei neuen Mails im Posteingang benachrichtigen** (an). Franko meldet neue ungelesene Mails mit Absender und Betreff; ein Klick auf die Meldung öffnet die Mail. Kommen mehr als drei auf einmal, gibt es eine Sammelmeldung. Beim Start meldet Franko nichts, was schon vorher da war.
- **Konto entfernen** (unter **SERVER**, mit **Endgültig entfernen** bestätigen): löscht Cache, Postausgang und gespeicherte Zugangsdaten des Kontos; die Mails auf dem Server bleiben. Siehe [Konto entfernen](../../erste-schritte/konto-einrichten/#konto-entfernen).

## Sonderordner

Pro Konto unter **KONTEN**: Zuordnung der Ordner zu den Rollen, Standardziele, Anzeige zugeordneter Ordner im Baum, Standardziele auch am Server markieren (aus); dazu **Mails dieses Kontos auch unter „Gemeinsam“ zeigen** (an). Welche Ordner unter **Gemeinsam** stehen, gilt für alle Konten und steht unter **Allgemein**. Siehe [Sonderordner](../../ordnen/sonderordner/).

## Aktionsleiste

Eigene Verschiebe-Knöpfe anlegen, sortieren, ausblenden. Siehe [Verschiebe-Knöpfe](../../ordnen/verschiebe-knoepfe/).

## Lesen

- **Bevorzugte Fassung:** HTML oder Text.
- **Schrift für Textmails:** proportional oder feste Zeichenbreite.
- **Als gelesen markieren:** sofort, nach einer Verzögerung oder nie automatisch.
- **Externe Inhalte:** nie automatisch, vertrauenswürdige Absender, immer; Liste der freigegebenen Absender und Domains. Siehe [Bilder und Datenschutz](../../lesen/bilder-und-datenschutz/).
- **Konversationen:** **Mails als Konversationen zeigen** (Vorgabe für alle Ordner; einzelne Ordner per Rechtsklick → **Als Konversationen anzeigen**); **Eigene Antworten in Konversationen zeigen**. Siehe [Konversationen](../../lesen/threads/).

## Schreiben

- **Senden verzögern:** aus, 5, 10, 20 oder 30 Sekunden.
- **Rechtschreibprüfung:** gefundene Wörterbücher; fehlen sie unter Linux, der Befehl zum Installieren mit **Befehl kopieren** und **Erneut suchen**.
- **Benutzerwörterbuch** der Rechtschreibprüfung.
- **Prüfungen vor dem Senden:** **Auf leeren Betreff hinweisen** und **Auf vergessenen Anhang hinweisen** ein- oder ausschalten. Auf zu große Mails weist Franko immer hin, wenn der Server eine Grenze nennt.

## Signaturen

Die Liste deiner Signaturen und die Trennzeile `-- `. Siehe [Identitäten und Signaturen](../../schreiben/identitaeten-und-signaturen/).

## Schlüssel & Zertifikate

Eigene und fremde OpenPGP-Schlüssel und S/MIME-Zertifikate – **Schlüssel erzeugen**, **Importieren …**, Exportieren, **Als überprüft markieren**, **Zertifikat vertrauen** und **Löschen**. Ohne Schlüsselbund schützt ein Feld **Passphrase** neue eigene Schlüssel. Darunter die **ANGEBOTENEN SCHLÜSSEL** mit **Schlüssel übernehmen** und **Nicht übernehmen**, die Wahl **Schlüssel aus Mails** (*Nachfragen*, *Automatisch übernehmen*, *Nie*), die **SCHLÜSSELVERZEICHNISSE** (je Verzeichnis ein Haken, dazu **Automatisch suchen** und **Schlüssel regelmäßig aktualisieren**) und **Betreff verschlüsseln**. Siehe [Schlüssel verwalten](../../sicherheit/schluessel-verwalten/), [Schlüsselverzeichnisse](../../sicherheit/schluessel-verwalten/#schlüsselverzeichnisse) und [Verschlüsselung und Signaturen](../../sicherheit/verschluesselung/#betreff-verschlüsseln).

## Tastenkürzel

Die Liste aller Befehle mit ihrem Kürzel. **Ändern** und dann die neuen Tasten drücken (**Esc** bricht ab), **Kein Kürzel** nimmt das Kürzel weg, **Zurücksetzen** stellt den Standard wieder her, **Alle zurücksetzen** alle. Ist ein Kürzel doppelt belegt, steht darunter **Doppelt belegt mit: …**; es gilt das geänderte. Siehe [Tastenkürzel](../tastenkuerzel/).

## Erweitert

- **Cache leeren:** je Konto oder für **Alle Konten**. Löscht die lokale Kopie der Mails; Franko lädt sie vom Server neu, auf dem Server geht nichts verloren. Postausgang, lokal gesicherte Entwürfe und noch nicht übertragene Änderungen bleiben erhalten.
- **Protokoll:** **Normal** oder **Ausführlich** (für die Fehlersuche). Das Protokoll enthält keine Passwörter und keine Mailinhalte, Adressen nur gekürzt.
- **Speicherorte** von Einstellungen, Cache und Protokoll, jeweils mit **Öffnen**.
