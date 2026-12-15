---
title: Schlüssel verwalten
description: Eigene OpenPGP-Schlüssel und S/MIME-Zertifikate einrichten, fremde Schlüssel übernehmen und prüfen.
sidebar:
  order: 3
---

Alle Schlüssel und Zertifikate findest du an einer Stelle: **Einstellungen → Schlüssel & Zertifikate**.

## Eigener OpenPGP-Schlüssel

- **Neu erzeugen:** **Schlüssel erzeugen**, Identität wählen, fertig. Franko erzeugt einen modernen Schlüssel für die Adresse dieser Identität.
- **Importieren:** **Importieren** und eine Schlüsseldatei wählen (z. B. aus GnuPG exportiert mit `gpg --export-secret-keys --armor`).

Gib deinen **öffentlichen** Schlüssel an Menschen weiter, die dir verschlüsselt schreiben wollen: **Öffentlichen Schlüssel exportieren** oder **An Mail anhängen**.

## Eigenes S/MIME-Zertifikat

S/MIME-Zertifikate erhältst du von einer Zertifizierungsstelle oder deiner IT-Abteilung, meist als PKCS#12-Datei (`.p12` oder `.pfx`) mit Passwort. Wähle **Importieren**, die Datei und gib das Passwort ein.

## Wo private Schlüssel liegen

Private Schlüssel speichert Franko im Schlüsselbund deines Systems. Alternativ – etwa wenn es keinen Schlüsselbund gibt – liegen sie mit einer Passphrase geschützt in Frankos Datenordner; Franko fragt die Passphrase dann bei Bedarf ab.

:::caution[Sicherung]
Ohne deinen privaten Schlüssel kannst du an dich verschlüsselte Mails nie wieder lesen. Bewahre eine Sicherungskopie (**Exportieren → Mit privatem Schlüssel**) an einem sicheren Ort auf.
:::

## Schlüssel anderer

Franko sammelt Schlüssel deiner Kommunikationspartner auf mehreren Wegen:

- **Aus signierten Mails:** S/MIME-Zertifikate und OpenPGP-Schlüssel, die einer Mail beiliegen, übernimmt Franko.
- **Autocrypt:** Viele Mailprogramme senden ihren Schlüssel unsichtbar im Mailkopf mit. Franko liest ihn aus.
- **Web Key Directory (WKD):** Beim Verfassen kann Franko den Schlüssel beim Mailanbieter des Empfängers nachschlagen.
- **Manuell:** **Importieren** und eine Schlüsseldatei wählen.

## Vertrauen

**OpenPGP:** Den ersten Schlüssel, den Franko für eine Adresse sieht, merkt es sich („Vertrauen beim ersten Kontakt“). Ändert er sich später, zeigt das Siegel Gelb. Willst du ganz sicher sein, vergleiche den **Fingerabdruck** mit deinem Gegenüber, etwa am Telefon, und klicke auf **Als überprüft markieren**.

**S/MIME:** Zertifikate prüft Franko gegen die Zertifizierungsstellen deines Systems. Läuft ein Zertifikat bald ab – dein eigenes oder das eines Empfängers –, weist Franko dich darauf hin.

:::note
Smartcards und Hardware-Token (z. B. YubiKey) sowie eine Anbindung an GnuPG unterstützt Franko in Version 1 nicht.
:::
