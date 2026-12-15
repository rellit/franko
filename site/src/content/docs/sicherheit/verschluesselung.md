---
title: Verschlüsselung und Signaturen
description: Signierte und verschlüsselte Mails mit S/MIME und OpenPGP lesen und senden.
sidebar:
  order: 2
---

Franko beherrscht die beiden verbreiteten Verfahren für Ende-zu-Ende-Sicherheit bei E-Mail: **S/MIME** (verbreitet in Firmen und Behörden, mit Zertifikaten von Zertifizierungsstellen) und **OpenPGP** (verbreitet bei Privatleuten und in Open-Source-Projekten, mit selbst erzeugten Schlüsseln).

- Eine **Signatur** beweist, dass die Mail vom Absender stammt und unterwegs nicht verändert wurde.
- **Verschlüsselung** sorgt dafür, dass nur die Empfänger die Mail lesen können – auch dein Mailanbieter nicht.

Für beides brauchst du einen eigenen Schlüssel bzw. ein Zertifikat, siehe [Schlüssel verwalten](../schluessel-verwalten/).

## Signierte Mails lesen

Franko prüft Signaturen automatisch und zeigt das Ergebnis als Siegel im Mailkopf:

| Siegel | Bedeutung |
| --- | --- |
| Grün – **Signatur gültig** | Die Mail ist unverändert und stammt vom Inhaber des Schlüssels, dem du vertraust |
| Gelb – **Gültig, Schlüssel unbekannt oder neu** | Die Mail ist unverändert, aber Franko kennt den Schlüssel noch nicht oder er hat sich geändert. Vergleiche den Fingerabdruck, wenn es wichtig ist |
| Rot – **Ungültig oder verändert** | Die Mail wurde nach dem Signieren verändert oder die Signatur ist kaputt. Sei vorsichtig |

Ein Klick auf das Siegel zeigt das Zertifikat bzw. den Fingerabdruck des Schlüssels.

## Verschlüsselte Mails lesen

Ist eine Mail an dich verschlüsselt und liegt dein Schlüssel vor, entschlüsselt Franko sie beim Öffnen. Ein **Schloss** im Mailkopf zeigt das an. Den entschlüsselten Inhalt speichert Franko nicht – deshalb findet die Suche keine Wörter aus verschlüsselten Mails.

Mails mit OpenPGP-Block mitten im Text (`-----BEGIN PGP MESSAGE-----`) kann Franko ebenfalls lesen.

## Signiert und verschlüsselt senden

Im Verfassen-Fenster stehen zwei Schalter: **Signieren** und **Verschlüsseln**.

- **Signieren** geht immer, wenn für deine Identität ein eigener Schlüssel eingerichtet ist. Ob standardmäßig signiert wird, legst du in der [Identität](../../schreiben/identitaeten-und-signaturen/) fest.
- **Verschlüsseln** geht nur, wenn Franko für **alle** Empfänger einen Schlüssel kennt. Fehlt einer, ist der Empfänger-Chip markiert. Franko bietet dir dann an, im Internet nach dem Schlüssel zu suchen (Web Key Directory) oder die Mail **nur zu signieren**.
- Liegen für alle Empfänger Schlüssel vor, schlägt Franko das Verschlüsseln von sich aus vor.

Ist **Verschlüsseln** eingeschaltet, verschickt Franko die Mail niemals unverschlüsselt.

Die Kopie in **Gesendet** verschlüsselt Franko zusätzlich mit deinem eigenen Schlüssel, damit du sie später noch lesen kannst.

:::note[Was nicht verschlüsselt wird]
Betreff, Absender, Empfänger und Datum bleiben bei beiden Verfahren lesbar, weil Mailserver sie für die Zustellung brauchen. Schreibe Vertrauliches deshalb nicht in den Betreff.
:::
