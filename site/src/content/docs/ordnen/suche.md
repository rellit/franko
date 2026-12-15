---
title: Suche
description: Mails finden – im aktuellen Ordner, im Konto oder überall, mit Filtern und Kurzbefehlen.
sidebar:
  order: 4
---

Das Suchfeld sitzt rechts in der Aktionsleiste. **Strg+F** (macOS: **Cmd+F**) springt hinein, **Esc** beendet die Suche und bringt dich zur vorherigen Ansicht zurück.

## Wo gesucht wird

Neben dem Suchfeld wählst du den Bereich: **Dieser Ordner**, **Dieses Konto** oder **Alle Konten**. In einer Rolle wie Gesendet sucht „Dieser Ordner“ in allen zugeordneten Ordnern.

Franko sucht zuerst in seinem lokalen Speicher – das geht sofort. Mails, deren Inhalt noch nicht heruntergeladen ist, durchsucht es zusätzlich auf dem Server. Diese Treffer erscheinen etwas später und sind gekennzeichnet.

:::note
Verschlüsselte Mails werden nicht in den Suchindex aufgenommen, damit ihr Inhalt nicht unverschlüsselt auf der Festplatte liegt. Ihre Absender und Betreffzeilen findest du trotzdem.
:::

## Was du eingeben kannst

Einfach Wörter: Franko findet Mails, in denen alle Wörter vorkommen – in Absender, Empfängern, Betreff oder Text. Groß- und Kleinschreibung spielt keine Rolle. Wörter in Anführungszeichen werden als zusammenhängende Wortgruppe gesucht.

Zum Eingrenzen gibt es Kurzbefehle:

| Eingabe | Findet |
| --- | --- |
| `from:anna` | Mails von Absendern, deren Name oder Adresse „anna“ enthält |
| `to:team@beispiel.de` | Mails an diese Adresse (auch in Cc) |
| `subject:rechnung` | „rechnung“ im Betreff |
| `has:attachment` | Mails mit Anhang |
| `is:unread` | ungelesene Mails |

Kombinieren geht beliebig: `from:anna subject:"Angebot 2027" has:attachment`.

## Filter

Unter dem Suchfeld kannst du Treffer mit Chips weiter eingrenzen: **Ungelesen**, **Markiert**, **Mit Anhang**, **Zeitraum** und **Konto**.

Mit den Treffern arbeitest du wie mit jeder anderen Liste: auswählen, verschieben, archivieren, öffnen.
