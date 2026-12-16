---
title: Suche
description: Mails finden – im aktuellen Ordner, im Konto oder überall, mit Filtern und Kurzbefehlen.
sidebar:
  order: 4
---

Das Suchfeld sitzt rechts in der Aktionsleiste. **Strg+F** (macOS: **Cmd+F**) springt hinein. Sobald du tippst, zeigt die Liste statt des Ordners die **Suchergebnisse** – jeder Buchstabe grenzt sofort weiter ein.

**Esc** (oder das **×** im Feld) beendet die Suche und bringt dich genau zur vorherigen Ansicht zurück: derselbe Ordner, dieselben Filter, dieselbe Auswahl, dieselbe Scrollposition. Wählst du stattdessen links einen anderen Ordner, endet die Suche dort.

## Wo gesucht wird

Neben dem Suchfeld wählst du den Bereich:

- **Dieser Ordner** – die Ansicht, aus der du kommst. In einer Rolle wie Gesendet oder im gemeinsamen Posteingang sind das alle zugeordneten Ordner.
- **Dieses Konto** – alle Ordner des Kontos. Im gemeinsamen Posteingang ist das das Konto der gewählten Mail, ohne Auswahl das erste Konto.
- **Alle Konten** – alle Ordner aller Konten.

Franko sucht zuerst in seinem lokalen Speicher – das geht sofort. Neue Mails kommen im Hintergrund in den Suchindex, kurz nachdem sie angekommen sind.

Mails, deren Inhalt noch nicht heruntergeladen ist (zum Beispiel ältere als der Vorab-Zeitraum des Kontos), durchsucht Franko zusätzlich auf dem Server: nach einer kurzen Tipp-Pause oder sofort mit **Enter**. Unter der Überschrift steht dann „Server wird durchsucht …“. Treffer vom Server erscheinen etwas später und tragen ein kleines Server-Symbol. Ohne Verbindung entfällt dieser Teil.

:::note
Verschlüsselte Mails werden nicht in den Suchindex aufgenommen, damit ihr Inhalt nicht unverschlüsselt auf der Festplatte liegt. Ihre Absender und Betreffzeilen findest du trotzdem.
:::

## Was du eingeben kannst

Einfach Wörter: Franko findet Mails, in denen alle Wörter vorkommen – in Absender, Empfängern, Betreff oder Text. Es genügt der Anfang eines Worts: `rech` findet „Rechnung“ und „Rechner“. Groß- und Kleinschreibung spielt keine Rolle, Akzente auch nicht: `marz` findet „März“, und „ß“ ist dasselbe wie „ss“. „ue“ ist allerdings nicht „ü“.

Wörter in Anführungszeichen werden als zusammenhängende Wortgruppe gesucht: `"größe passt"`.

Zum Eingrenzen gibt es Kurzbefehle:

| Eingabe | Findet |
| --- | --- |
| `from:anna` | Mails von Absendern, in deren Name oder Adresse ein Wort mit „anna“ beginnt |
| `to:team@beispiel.de` | Mails an diese Adresse (auch in Cc) |
| `subject:rechnung` | „rechnung“ im Betreff |
| `has:attachment` | Mails mit Anhang |
| `is:unread` | ungelesene Mails |

Kombinieren geht beliebig: `from:anna subject:"Angebot 2027" has:attachment`. Was Franko nicht als Kurzbefehl erkennt – etwa `foo:bar` –, sucht es einfach als Text; eine Fehlermeldung gibt es nicht.

Der Server vergleicht etwas großzügiger (er findet Wörter auch mitten im Text); deshalb kann er Mails finden, die die lokale Suche auslässt.

## Filter

Über den Treffern grenzt du mit Chips weiter ein: **Ungelesen**, **Markiert**, **Mit Anhang**, **Zeitraum** (Jederzeit, Letzte 7 Tage, Letzte 30 Tage, Letztes Jahr) und – bei mehreren Konten – **Konto**.

## Mit den Treffern arbeiten

Die Treffer stehen einzeln, nicht als Konversationen. Gefundene Wörter sind in der Liste (Absender, Betreff) und in der Vorschau (Betreff und Text) hervorgehoben; in der HTML-Ansicht einer Mail markiert Franko nichts.

Ansonsten arbeitest du mit den Treffern wie mit jeder anderen Liste: auswählen, verschieben, archivieren, öffnen.
