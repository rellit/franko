---
title: Aktionen und Rückgängig
description: Verschieben, archivieren, löschen, als Spam melden, auswählen und per Drag & Drop ordnen – und alles rückgängig machen.
sidebar:
  order: 2
---

Jede Aktion wirkt auf die gesamte Auswahl – auch, wenn die Mails aus verschiedenen Konten stammen. Jede Aktion gibt es in der Aktionsleiste, im Kontextmenü (Rechtsklick) und per Tastenkürzel.

## Auswählen

| Was | Wie |
| --- | --- |
| Eine Mail | Klick, oder Pfeiltasten |
| Einzelne dazu oder weg | Strg+Klick (macOS: Cmd+Klick) |
| Einen Bereich | Shift+Klick, oder Shift+Pfeiltasten |
| Alles in der Liste | Strg+A (macOS: Cmd+A) |

Bei mehreren ausgewählten Mails zeigt die Vorschau „N Nachrichten ausgewählt“ und die passenden Aktionen.

## Die Aktionen

| Aktion | Wirkung | Kürzel |
| --- | --- | --- |
| **Archiv** | Verschiebt ins Standardziel der Rolle Archiv des jeweiligen Kontos | A |
| **Spam** | Verschiebt ins Standardziel der Rolle Spam des jeweiligen Kontos und meldet die Mail dem Server als Spam | J |
| **Kein Spam** | (nur im Spam) zurück in den Posteingang, meldet „kein Spam“ | Shift+J |
| **Löschen** | Verschiebt in den Papierkorb | Entf |
| **Endgültig löschen** | Löscht ohne Papierkorb, mit Rückfrage | Shift+Entf |
| **Gelesen** | Schaltet gelesen/ungelesen um | M |
| **Markieren** | Setzt oder entfernt das Fähnchen | S |
| Eigene Knöpfe | siehe [Verschiebe-Knöpfe](../verschiebe-knoepfe/) | Alt+1 … Alt+9 |

Löschen im **Papierkorb** löscht endgültig (mit Rückfrage).

### Der Spam-Knopf

**Spam** verschiebt die Mail und setzt zusätzlich eine Markierung, die viele Server zum Lernen nutzen: Ihr Spamfilter erkennt ähnliche Mails künftig selbst. Im Spam-Ordner wird aus dem Knopf **Kein Spam** – das verschiebt die Mail zurück in den Posteingang und teilt dem Server mit, dass er sich geirrt hat.

## Ziehen und Ablegen

- **Mails auf einen Ordner ziehen** verschiebt sie. Mit gedrückter **Strg**-Taste (macOS: **Alt**) wird kopiert.
- **Mails auf eine Rolle ziehen** (z. B. Archiv) legt sie im Standardziel dieser Rolle ab.
- **Mails auf einen Ordner eines anderen Kontos ziehen** kopiert sie dorthin und löscht sie im ursprünglichen Konto – nach einer Rückfrage.
- **Ordner im Baum ziehen** hängt sie um.
- **Dateien** aus dem Dateimanager kannst du ins Verfassen-Fenster ziehen, um sie anzuhängen.

Beim Ziehen zeigt Franko an, wie viele Mails du gerade bewegst, und hebt das Ziel hervor.

## Rückgängig statt Rückfrage

Franko fragt nicht „Wirklich verschieben?“. Stattdessen passiert die Aktion sofort, und unten erscheint für einige Sekunden eine Leiste:

> 3 Nachrichten nach Archiv verschoben – **Rückgängig**

Ein Klick auf **Rückgängig** oder **Strg+Z** (macOS: **Cmd+Z**) holt alles zurück. Das funktioniert für Verschieben, Archivieren, Spam, Löschen und Markieren – auch mehrere Schritte hintereinander.

Nachgefragt wird nur in zwei Fällen, die sich nicht einfach umkehren lassen: beim **endgültigen Löschen** und beim **Verschieben zwischen Konten**.

## Offline arbeiten

Alle Aktionen funktionieren auch ohne Verbindung. Franko zeigt das Ergebnis sofort an und gleicht mit dem Server ab, sobald er wieder erreichbar ist. Wurde eine Mail inzwischen anderswo gelöscht oder verschoben, verwirft Franko die Aktion still.
