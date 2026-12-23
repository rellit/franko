---
title: Schlüssel verwalten
description: Eigene OpenPGP-Schlüssel und S/MIME-Zertifikate einrichten, fremde Schlüssel übernehmen und prüfen.
sidebar:
  order: 3
---

Alle Schlüssel und Zertifikate findest du an einer Stelle: **Einstellungen → Schlüssel & Zertifikate**. Oben stehen unter **EIGENE SCHLÜSSEL** deine Schlüssel mit privatem Teil, darunter unter **SCHLÜSSEL ANDERER** die Schlüssel deiner Kommunikationspartner und unter **ANGEBOTENE SCHLÜSSEL** Schlüssel, die mit Mails kamen und noch auf dein Ja warten. Jede Karte zeigt Name und Adresse, das Verfahren, den Fingerabdruck, den Algorithmus und wie lange der Schlüssel gilt – **Läuft bald ab** und **Abgelaufen** stehen in Warnfarbe.

## Eigener OpenPGP-Schlüssel

- **Neu erzeugen:** Identität in der Auswahlliste wählen, dann **Schlüssel erzeugen**. Franko erzeugt einen modernen Schlüssel (Ed25519/Cv25519) für die Adresse dieser Identität.
- **Importieren:** **Importieren …** und eine Schlüsseldatei wählen (z. B. aus GnuPG exportiert mit `gpg --export-secret-keys --armor`). Ist die Datei mit einer Passphrase geschützt, fragt Franko danach.

Gib deinen **öffentlichen** Schlüssel an Menschen weiter, die dir verschlüsselt schreiben wollen: **Öffentlichen Schlüssel exportieren** speichert ihn als `.asc`-Datei, **An Mail anhängen** öffnet eine neue Mail mit dem Schlüssel als Anhang.

Meist ist das gar nicht nötig: Franko schickt deinen öffentlichen Schlüssel mit jeder Mail unsichtbar im Mailkopf mit (Autocrypt), auf Wunsch zusätzlich als Anhang. Das stellst du an der [Identität](../../schreiben/identitaeten-und-signaturen/) ein.

## Eigenes S/MIME-Zertifikat

S/MIME-Zertifikate erhältst du von einer Zertifizierungsstelle oder deiner IT-Abteilung, meist als PKCS#12-Datei (`.p12` oder `.pfx`) mit Passwort. Wähle **Importieren …**, die Datei und gib das Passwort ein. Eine PEM-Datei, die Zertifikat und ungeschützten privaten Schlüssel zusammen enthält, geht auch.

Eigene S/MIME-Schlüssel müssen RSA-Schlüssel sein. **Zertifikat exportieren** speichert dein Zertifikat ohne privaten Schlüssel, etwa für Kollegen.

## Wo private Schlüssel liegen

Private Schlüssel liegen in Frankos Datenordner, immer mit einer Passphrase geschützt. Die Passphrase legt Franko im Schlüsselbund deines Systems ab und entsperrt den Schlüssel damit von selbst.

Gibt es keinen Schlüsselbund, steht auf der Seite ein Feld **Passphrase**: Damit schützt Franko neue eigene Schlüssel, und es fragt sie ab, sobald du eine verschlüsselte Mail liest oder signiert sendest.

:::caution[Sicherung]
Ohne deinen privaten Schlüssel kannst du an dich verschlüsselte Mails nie wieder lesen. Bewahre eine Sicherungskopie an einem sicheren Ort auf: **Mit privatem Schlüssel exportieren**, eine Passphrase für die Sicherung wählen, **Exportieren**. Die Passphrase brauchst du beim Einspielen.
:::

## Schlüssel anderer

Franko sammelt Schlüssel deiner Kommunikationspartner auf mehreren Wegen:

- **Aus signierten Mails:** S/MIME-Zertifikate, die in einer gültigen Signatur stecken, übernimmt Franko.
- **Mit Mails mitgeschickt:** Viele Mailprogramme senden ihren OpenPGP-Schlüssel unsichtbar im Mailkopf mit (Autocrypt) oder hängen ihn an. Franko merkt ihn sich beim Öffnen der Mail als Angebot – siehe [Mitgeschickte Schlüssel](#mitgeschickte-schlüssel).
- **Web Key Directory (WKD):** Beim Verfassen schlägt **Schlüssel suchen (WKD)** den Schlüssel beim Mailanbieter des Empfängers nach.
- **Manuell:** **Importieren …** und eine Schlüsseldatei wählen, etwa einen Schlüssel, den dir jemand als Anhang geschickt hat.

## Mitgeschickte Schlüssel

Einen Schlüssel, der mit einer Mail kam, übernimmt Franko nicht ungefragt – sonst könnte jeder, der eine Mail unter fremdem Namen schickt, einen eigenen Schlüssel unterschieben. Stattdessen steht über der Mail eine Leiste „‹Name› hat einen OpenPGP-Schlüssel mitgeschickt.“ mit dem Fingerabdruck und zwei Knöpfen:

- **Schlüssel übernehmen** – ab jetzt verschlüsselt Franko an diesen Schlüssel und prüft Signaturen damit; das Siegel wird grün.
- **Nicht übernehmen** – die Leiste verschwindet, und derselbe Schlüssel wird nicht noch einmal angeboten. Gleich danach holt **Rückgängig** das Angebot zurück.

Bis du ihn übernimmst, zeigt das Siegel einer damit signierten Mail Gelb, und die Details sagen „Schlüssel nicht übernommen“. Alle offenen Angebote stehen außerdem auf dieser Seite unter **ANGEBOTENE SCHLÜSSEL**, mit Herkunft, Datum und denselben Knöpfen, und im Verfassen-Fenster, sobald du einem solchen Empfänger verschlüsselt schreiben willst.

Franko findet mitgeschickte Schlüssel

- im Mailkopf (Autocrypt),
- als angehängte Schlüsseldatei (`.asc` bzw. `application/pgp-keys`), wenn sie zur Absenderadresse passt,
- in verschlüsselten Mails an mehrere Empfänger: Darin stecken oft die Schlüssel der übrigen Empfänger (Autocrypt-Gossip), damit alle einander verschlüsselt antworten können. Franko liest sie nur aus Mails mit gültiger Signatur.

Wie Franko damit umgeht, stellst du auf dieser Seite unter **Schlüssel aus Mails** ein:

| Wahl | Wirkung |
| --- | --- |
| *Nachfragen* (Vorgabe) | Wie oben: Angebot mit Leiste im Mailkopf |
| *Automatisch übernehmen* | Der erste Schlüssel für eine Adresse gilt sofort („Vertrauen beim ersten Kontakt“). Ein **anderer** Schlüssel für eine bekannte Adresse wird weiterhin nur angeboten |
| *Nie* | Franko übernimmt keine Schlüssel aus Mails und merkt sich auch keine Angebote |

Eine neue Fassung eines Schlüssels, den du schon hast – etwa mit verlängerter Gültigkeit oder einem Widerruf –, führt Franko ohne Nachfrage zusammen. Schickt jemand einen **anderen** Schlüssel als den bekannten, sagt die Leiste das ausdrücklich („… einen anderen OpenPGP-Schlüssel mitgeschickt als den bisher bekannten“). Vergleiche dann besser den Fingerabdruck, bevor du ihn übernimmst.

Aus fremden Schlüsseln entfernt Franko beim Übernehmen und Importieren Beglaubigungen durch Dritte und Fotos. Sehr große Schlüssel (über 256 KB, im Mailkopf über 32 KB) lehnt es ab. Schlüssel, die Franko schon vor dieser Version kannte, gelten weiter als übernommen.

## Vertrauen

**OpenPGP:** Den ersten Schlüssel, den du für eine Adresse übernimmst, importierst oder per WKD findest, merkt sich Franko („Vertrauen beim ersten Kontakt“). Ändert er sich später, zeigt das Siegel Gelb, bis du **Neuen Schlüssel annehmen** wählst. Willst du ganz sicher sein, vergleiche den **Fingerabdruck** mit deinem Gegenüber, etwa am Telefon, und klicke auf **Als überprüft markieren** – hier oder in den Details des Siegels. **Überprüfung zurücknehmen** macht das rückgängig.

**S/MIME:** Zertifikate prüft Franko gegen die Zertifizierungsstellen deines Systems. Zertifikate ohne anerkannte Stelle, etwa aus der eigenen Firma, kannst du mit **Zertifikat vertrauen** annehmen; **Nicht mehr vertrauen** nimmt das zurück. Sperrlisten (CRL) und OCSP fragt Franko nicht ab.

## Schlüssel löschen

**Löschen** fragt auf der Karte nach, weil es sich nicht rückgängig machen lässt; erst **Endgültig löschen** entfernt den Schlüssel. Bei einem eigenen Schlüssel löscht Franko auch seine Passphrase aus dem Schlüsselbund – sichere ihn vorher, wenn du an dich verschlüsselte Mails noch lesen willst.

:::note
Smartcards und Hardware-Token (z. B. YubiKey) sowie eine Anbindung an GnuPG unterstützt Franko in Version 1 nicht.
:::
