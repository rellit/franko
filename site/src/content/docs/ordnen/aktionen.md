---
title: Aktionen und Rückgängig
description: Verschieben, archivieren, löschen, als Spam melden, auswählen und per Drag & Drop ordnen – und alles rückgängig machen.
sidebar:
  order: 2
---

Jede Aktion wirkt auf die gesamte Auswahl – auch, wenn die Mails aus verschiedenen Konten stammen. Jede Aktion gibt es in der Aktionsleiste, im Kontextmenü (Rechtsklick auf eine Mail) und per Tastenkürzel. Ein Mail-Fenster hat dieselbe Leiste wie das Hauptfenster, samt deinen [Verschiebe-Knöpfen](../verschiebe-knoepfe/); sie und die Tastenkürzel wirken dort auf die Mail in diesem Fenster. Verlässt die Mail dabei ihren Ordner, zeigt das Fenster die nächste Mail (gibt es keine, schließt es sich). **Endgültig löschen** steht dort im Menü **…**.

## Auswählen

| Was | Wie |
| --- | --- |
| Eine Mail | Klick, oder Pfeiltasten |
| Einzelne dazu oder weg | Strg+Klick (macOS: Cmd+Klick) |
| Einen Bereich | Shift+Klick, oder Shift+Pfeiltasten |
| Alles in der Liste | Strg+A (macOS: Cmd+A) |

Bei mehreren ausgewählten Mails zeigt die Vorschau „N Nachrichten ausgewählt“; die Aktionen der Leiste wirken dann auf alle.

## Die Aktionen

| Aktion | Wirkung | Kürzel |
| --- | --- | --- |
| **Archivieren** | Verschiebt ins Standardziel der Rolle Archiv des jeweiligen Kontos | A |
| **Spam** | Verschiebt ins Standardziel der Rolle Spam des jeweiligen Kontos und meldet die Mail dem Server als Spam | J |
| **Kein Spam** | (nur im Spam) zurück in den Posteingang, meldet „kein Spam“ | Shift+J |
| **Löschen** | Verschiebt in den Papierkorb | Entf |
| **Endgültig löschen** | Löscht ohne Papierkorb, mit Rückfrage | Shift+Entf |
| **Gelesen umschalten** | Schaltet gelesen/ungelesen um | M |
| **Markieren** | Setzt oder entfernt das Fähnchen | S |
| Eigene Knöpfe | siehe [Verschiebe-Knöpfe](../verschiebe-knoepfe/) | Alt+1 … Alt+9 |

Löschen im **Papierkorb** löscht endgültig (mit Rückfrage).

Was eine Aktion aus der Liste nimmt – Löschen, Archivieren, Spam, Verschieben –, verschwindet sofort; im selben Moment ist die nächste Mail ausgewählt (gab es keine, die vorige).

### Der Spam-Knopf

**Spam** verschiebt die Mail und setzt zusätzlich eine Markierung, die viele Server zum Lernen nutzen: Ihr Spamfilter erkennt ähnliche Mails künftig selbst. Im Spam-Ordner wird aus dem Knopf **Kein Spam** – das verschiebt die Mail zurück in den Posteingang und teilt dem Server mit, dass er sich geirrt hat.

## Ziehen und Ablegen

- **Mails auf einen Ordner ziehen** verschiebt sie. Mit gedrückter **Strg**-Taste (macOS: **Alt**) wird kopiert.
- **Mails auf eine Rolle ziehen** (z. B. Archiv) legt sie im Standardziel dieser Rolle ab.
- **Mails auf einen Ordner eines anderen Kontos ziehen** kopiert sie dorthin und löscht sie im ursprünglichen Konto – nach einer Rückfrage.
- **Mails auf den Namen eines zugeklappten Kontos ziehen** legt sie in dessen Posteingang ab.
- **Ordner im Baum ziehen** hängt sie um.
- **Dateien** aus dem Dateimanager kannst du ins Verfassen-Fenster ziehen, um sie anzuhängen.

Beim Ziehen hängt unter dem Mauszeiger eine kleine Anzeige, wie viele Mails du gerade bewegst. Das Ziel unter dem Zeiger bekommt einen kräftigen Rahmen in der Akzentfarbe.

## Rückgängig statt Rückfrage

Franko fragt nicht „Wirklich verschieben?“. Stattdessen passiert die Aktion sofort, und unten erscheint für einige Sekunden eine Leiste:

> 3 Nachrichten nach Archiv verschoben – **Rückgängig**

Ein Klick auf **Rückgängig** oder **Strg+Z** (macOS: **Cmd+Z**) holt alles zurück. Das funktioniert für Verschieben, Archivieren, Spam, Löschen, Gelesen, Markieren und **Alle als gelesen markieren** – auch mehrere Schritte hintereinander. Eine **Kopie** nimmst du nicht zurück, sondern löschst sie einfach.

Nachgefragt wird nur, wo sich nichts einfach umkehren lässt: beim **endgültigen Löschen**, beim **Verschieben zwischen Konten** und beim **Löschen** oder **Leeren** eines Ordners. **Enter** bestätigt, **Esc** bricht ab.

## Offline arbeiten

Alle Aktionen funktionieren auch ohne Verbindung. Franko zeigt das Ergebnis sofort an und gleicht mit dem Server ab, sobald er wieder erreichbar ist. Wurde eine Mail inzwischen anderswo gelöscht oder verschoben, verwirft Franko die Aktion still.
