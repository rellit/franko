---
title: Schlüssel verwalten
description: Eigene OpenPGP-Schlüssel und S/MIME-Zertifikate einrichten, fremde Schlüssel übernehmen und prüfen.
sidebar:
  order: 3
---

Alle Schlüssel und Zertifikate findest du an einer Stelle: **Einstellungen → Schlüssel & Zertifikate**. Oben stehen unter **EIGENE SCHLÜSSEL** deine Schlüssel mit privatem Teil, darunter unter **SCHLÜSSEL ANDERER** die Schlüssel deiner Kommunikationspartner. Jede Karte zeigt Name und Adresse, das Verfahren, den Fingerabdruck, den Algorithmus und wie lange der Schlüssel gilt – **Läuft bald ab** und **Abgelaufen** stehen in Warnfarbe.

## Eigener OpenPGP-Schlüssel

- **Neu erzeugen:** Identität in der Auswahlliste wählen, dann **Schlüssel erzeugen**. Franko erzeugt einen modernen Schlüssel (Ed25519/Cv25519) für die Adresse dieser Identität.
- **Importieren:** **Importieren …** und eine Schlüsseldatei wählen (z. B. aus GnuPG exportiert mit `gpg --export-secret-keys --armor`). Ist die Datei mit einer Passphrase geschützt, fragt Franko danach.

Gib deinen **öffentlichen** Schlüssel an Menschen weiter, die dir verschlüsselt schreiben wollen: **Öffentlichen Schlüssel exportieren** speichert ihn als `.asc`-Datei, **An Mail anhängen** öffnet eine neue Mail mit dem Schlüssel als Anhang.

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
- **Autocrypt:** Viele Mailprogramme senden ihren OpenPGP-Schlüssel unsichtbar im Mailkopf mit. Franko liest ihn beim Öffnen der Mail aus.
- **Web Key Directory (WKD):** Beim Verfassen schlägt **Schlüssel suchen (WKD)** den Schlüssel beim Mailanbieter des Empfängers nach.
- **Manuell:** **Importieren …** und eine Schlüsseldatei wählen, etwa einen Schlüssel, den dir jemand als Anhang geschickt hat.

## Vertrauen

**OpenPGP:** Den ersten Schlüssel, den Franko für eine Adresse sieht, merkt es sich („Vertrauen beim ersten Kontakt“). Ändert er sich später, zeigt das Siegel Gelb, bis du **Neuen Schlüssel annehmen** wählst. Willst du ganz sicher sein, vergleiche den **Fingerabdruck** mit deinem Gegenüber, etwa am Telefon, und klicke auf **Als überprüft markieren** – hier oder in den Details des Siegels. **Überprüfung zurücknehmen** macht das rückgängig.

**S/MIME:** Zertifikate prüft Franko gegen die Zertifizierungsstellen deines Systems. Zertifikate ohne anerkannte Stelle, etwa aus der eigenen Firma, kannst du mit **Zertifikat vertrauen** annehmen; **Nicht mehr vertrauen** nimmt das zurück. Sperrlisten (CRL) und OCSP fragt Franko nicht ab.

## Schlüssel löschen

**Löschen** fragt auf der Karte nach, weil es sich nicht rückgängig machen lässt; erst **Endgültig löschen** entfernt den Schlüssel. Bei einem eigenen Schlüssel löscht Franko auch seine Passphrase aus dem Schlüsselbund – sichere ihn vorher, wenn du an dich verschlüsselte Mails noch lesen willst.

:::note
Smartcards und Hardware-Token (z. B. YubiKey) sowie eine Anbindung an GnuPG unterstützt Franko in Version 1 nicht.
:::
