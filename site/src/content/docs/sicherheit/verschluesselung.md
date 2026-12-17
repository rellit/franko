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
| Gelb – **Gültig, Schlüssel unbekannt oder neu** | Die Mail ist unverändert, aber Franko kennt den Schlüssel noch nicht, er hat sich geändert, das Zertifikat stammt nicht von einer vertrauenswürdigen Stelle oder die Absenderadresse passt nicht dazu. Vergleiche den Fingerabdruck, wenn es wichtig ist |
| Gelb – **Nicht prüfbar – Schlüssel fehlt** | Franko kennt den öffentlichen Schlüssel des Absenders nicht |
| Gelb – **Nicht prüfbar** | Das Signaturverfahren unterstützt Franko nicht |
| Rot – **Ungültig oder verändert** | Die Mail wurde nach dem Signieren verändert oder die Signatur ist kaputt. Franko zeigt den Inhalt trotzdem, mit einer roten Warnung darüber. Sei vorsichtig |

Ein Klick auf das Siegel klappt die Details auf: wer unterschrieben hat, der **Fingerabdruck** (OpenPGP) bzw. der SHA-256-Fingerabdruck des Zertifikats (S/MIME), wann signiert wurde, bei S/MIME Inhaber, Aussteller und Gültigkeit, dazu Hinweise wie „zum ersten Mal gesehen“ oder „läuft bald ab“. Dort stehen auch die Knöpfe

- **Als überprüft markieren** (OpenPGP) – nachdem du den Fingerabdruck mit dem Absender verglichen hast; **Überprüfung zurücknehmen** macht das rückgängig,
- **Neuen Schlüssel annehmen** – wenn ein Absender wirklich einen neuen Schlüssel hat,
- **Zertifikat vertrauen** (S/MIME) – für Zertifikate ohne anerkannte Zertifizierungsstelle, etwa aus der eigenen Firma; **Nicht mehr vertrauen** nimmt das zurück.

## Verschlüsselte Mails lesen

Ist eine Mail an dich verschlüsselt und liegt dein Schlüssel vor, entschlüsselt Franko sie beim Öffnen. Ein **Schloss** im Mailkopf zeigt das an; die Details nennen den Schlüssel, mit dem entschlüsselt wurde. Den entschlüsselten Inhalt speichert Franko nicht – er bleibt im Arbeitsspeicher, solange die Mail offen ist. Deshalb findet die Suche keine Wörter aus verschlüsselten Mails, und in der Mailliste steht statt einer Vorschau „Verschlüsselte Mail“.

Ist dein privater Schlüssel gesperrt (seine Passphrase liegt nicht im Schlüsselbund), zeigt Franko statt des Inhalts ein Feld für die Passphrase. Gib sie ein und wähle **Entsperren**. Mit **Passphrase im Schlüsselbund merken** fragt Franko beim nächsten Mal nicht mehr. In der Konversationsansicht öffnest du eine gesperrte Mail dazu in einem eigenen Fenster.

Ist die Mail an keinen deiner Schlüssel verschlüsselt, sagt Franko das – lesen kann sie dann niemand außer den eigentlichen Empfängern.

Mails mit OpenPGP-Block mitten im Text (`-----BEGIN PGP MESSAGE-----`) kann Franko ebenfalls lesen.

## Signiert und verschlüsselt senden

Im Verfassen-Fenster stehen zwei Schalter: **Signieren** und **Verschlüsseln**. Daneben steht das Verfahren der Identität (OpenPGP oder S/MIME).

- **Signieren** geht, wenn für deine Identität ein eigener Schlüssel eingerichtet ist. Ob neue Mails standardmäßig signiert werden, legst du in der [Identität](../../schreiben/identitaeten-und-signaturen/) fest.
- **Verschlüsseln** geht nur, wenn Franko für **alle** Empfänger einen Schlüssel kennt – und für dich selbst, damit du die Mail später noch lesen kannst. Empfänger mit Schlüssel zeigen ein Schloss im Chip; fehlt einer, ist sein Chip markiert. Ein Hinweis darunter bietet **Schlüssel suchen (WKD)** an, das beim Mailanbieter des Empfängers nachschlägt (Web Key Directory), oder **Nur signieren**.
- Liegen für alle Empfänger Schlüssel vor, schlägt Franko das Verschlüsseln von sich aus vor: **Verschlüsseln** oder **Nicht jetzt**.
- Antwortest du auf eine verschlüsselte Mail oder leitest sie weiter, ist **Verschlüsseln** schon eingeschaltet.

Ist **Verschlüsseln** eingeschaltet und fehlt ein Schlüssel, sendet Franko nicht – niemals unverschlüsselt. Ist dein Signaturschlüssel gesperrt, fragt das Verfassen-Fenster nach der Passphrase (**Entsperren**) und sendet danach.

Die Kopie in **Gesendet** ist ebenfalls verschlüsselt – mit deinem eigenen Schlüssel, damit du sie später noch lesen kannst.

Entwürfe verschlüsselter Mails und Antworten auf verschlüsselte Mails legt Franko nur verschlüsselt ab, mit deinem eigenen Schlüssel – auch im Ordner **Entwürfe** auf dem Server. Andere Mailprogramme sehen dort eine verschlüsselte Mail an dich.

:::note[Was nicht verschlüsselt wird]
Betreff, Absender, Empfänger und Datum bleiben bei beiden Verfahren lesbar, weil Mailserver sie für die Zustellung brauchen. Schreibe Vertrauliches deshalb nicht in den Betreff.

Bcc-Empfänger bekommen dieselbe verschlüsselte Mail wie alle anderen. Wer genau hinsieht, kann darin die Schlüsselkennungen aller Empfänger sehen – auch die der Bcc-Empfänger. Sollen Bcc-Empfänger wirklich verborgen bleiben, schicke ihnen die Mail getrennt.
:::
