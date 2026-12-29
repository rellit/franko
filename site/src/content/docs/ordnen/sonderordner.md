---
title: Sonderordner
description: Posteingang, Gesendet, Entwürfe, Archiv, Spam und Papierkorb – auch wenn dein Server mehrere Ordner dafür hat.
sidebar:
  order: 1
---

Jedes Postfach hat Ordner mit besonderer Aufgabe: Gesendetes, Entwürfe, Archiv, Spam, Papierkorb. Leider heißen sie je nach Server und Mailprogramm anders, und oft gibt es mehrere davon – etwa `Sent` von einem Programm und `Gesendet` von einem anderen. Franko löst das mit **Rollen**.

## Was eine Rolle ist

Eine Rolle ist ein Eintrag im Ordnerbaum, z. B. **Gesendet**. Hinter ihr können **beliebig viele Ordner** auf dem Server stehen:

- **Lesen:** Die Rolle zeigt die Mails **aller** zugeordneten Ordner zusammen.
- **Schreiben:** Alles, was in die Rolle wandert – eine gesendete Mail, ein Entwurf, ein Klick auf **Archiv** oder **Spam** –, landet im **Standardziel**. Das ist genau einer der zugeordneten Ordner.

Ein Beispiel: Deiner Rolle **Gesendet** sind `Sent` und `Gesendet` zugeordnet, `Sent` ist das Standardziel. In der Liste siehst du gesendete Mails aus beiden Ordnern; neue gesendete Mails legt Franko in `Sent` ab. Ein kleines Etikett in der Liste (bzw. die Spalte **Ordner**) zeigt, aus welchem Ordner eine Mail stammt.

Im Ordnerbaum steht jede Rolle eines Kontos genau einmal, immer in derselben Reihenfolge: Posteingang, Entwürfe, Gesendet, Archiv, Spam, Papierkorb – Rollen ohne Ordner fehlen. Hat eine Rolle mehrere Ordner, zeigt ein **Ebenen-Symbol** neben dem Namen das an. Die Zahl der ungelesenen Mails einer Rolle ist die Summe aller ihrer Ordner.

| Rolle | Typische Ordner auf dem Server |
| --- | --- |
| Posteingang | INBOX (immer genau dieser) |
| Entwürfe | Drafts, Entwürfe |
| Gesendet | Sent, Gesendet, Sent Items, Gesendete Objekte |
| Archiv | Archive, Archiv |
| Spam | Junk, Spam, Junk-E-Mail |
| Papierkorb | Trash, Papierkorb, Deleted Items, Gelöschte Elemente |

Eine Mail liegt immer in genau einem echten Ordner. Verschiebst du eine Mail **aus** einer Rolle, verlässt sie ihren tatsächlichen Ordner. Löschst du im Papierkorb endgültig, wird sie in dem Ordner gelöscht, in dem sie wirklich liegt.

## Automatische Zuordnung

Beim Einrichten eines Kontos ordnet Franko zu:

1. **Was der Server sagt:** Viele Server kennzeichnen ihre Sonderordner. Diese Ordner werden zugeordnet, der erste wird Standardziel.
2. **Was der Name verrät:** Ordner mit typischen Namen (siehe Tabelle, in mehreren Sprachen) schlägt Franko zusätzlich vor. Vorschläge werden nie von selbst Standardziel und wirken erst, wenn du sie anhakst.

Eine Ausnahme: Kennzeichnet dein Server eine Rolle gar nicht und passt **genau ein** Ordner zu ihrem Namen, nimmt Franko diesen Ordner gleich – sonst gäbe es zum Beispiel gar kein Gesendet. Passen mehrere, bleibt die Rolle leer, bis du auf der Seite **Sonderordner** einen Ordner anhakst und ein Ziel wählst.

## Zuordnung ändern

Öffne in den **Einstellungen** links unter **KONTEN** beim gewünschten Konto **Sonderordner** – oder klicke im Ordnerbaum mit der rechten Maustaste auf das Konto → **Sonderordner …**.

![Einstellungsseite Sonderordner mit Checkboxen und Standardziel](../../../assets/screens/franko-sonderordner-hell.png)

Für jede Rolle siehst du alle infrage kommenden Ordner mit ihrer **Herkunft**: z. B. „\Sent vom Server“ (der Server kennzeichnet ihn), „Namensvorschlag“ oder „Von dir zugeordnet“.

- **Haken** = der Ordner gehört zur Rolle, seine Mails werden angezeigt.
- **Runder Knopf (Ziel)** = dieser Ordner ist das Standardziel. Wählen kannst du nur angehakte Ordner.
- Mit **Weiteren Ordner einer Rolle zuordnen** wählst du eine Rolle und einen beliebigen Ordner und klickst auf **Zuordnen**.

Änderungen gelten sofort. Ordner, die einer Rolle zugeordnet sind, zeigt Franko nicht noch einmal im normalen Ordnerbaum, damit nichts doppelt steht. Das schaltest du mit **Zugeordnete Ordner im Ordnerbaum nicht noch einmal zeigen** ab.

### Auch am Server festlegen

Die Seite bietet die Option **Standardziele auch am Server markieren**. Dann kennzeichnet Franko die gewählten Standardziele auf dem Server als Sonderordner – auch Ziele, die du später änderst. **Achtung:** Das ändert auch das Verhalten deiner anderen Mailprogramme (z. B. auf dem Handy), die diese Kennzeichnung lesen. Deshalb ist die Option standardmäßig aus.

Dafür muss dein Server Sonderordner nachträglich festlegen können (die Erweiterung METADATA). Kann er das nicht, ist die Option ausgegraut und darunter steht „Dein Server unterstützt das nicht.“ Bevor Franko das erste Mal verbunden war, weiß es das noch nicht.

## Der gemeinsame Posteingang

Sobald zwei oder mehr Konten dazugehören, steht ganz oben im Ordnerbaum **Gemeinsam** mit dem **Posteingang** dieser Konten. Mit nur einem Konto fehlt der Abschnitt; Franko startet dann im Posteingang des Kontos. Jede Zeile trägt links den Farbstreifen ihres Kontos. Aktionen wirken immer im richtigen Konto: Ein Klick auf **Spam** verschiebt jede Mail in den Spam-Ordner **ihres eigenen** Kontos.

Ob es **Gemeinsam** gibt und welche Ordner dort erscheinen, legst du in den **Einstellungen** auf der Seite **Allgemein** im Abschnitt **Gemeinsame Ansicht** fest. **Konten oben unter „Gemeinsam“ zusammenfassen** schaltet den Abschnitt ein und aus, darunter hakst du die Ordner an. Anfangs sind es **Posteingang**, **Gesendet** und **Entwürfe**. Schaltest du die Ansicht aus, verschwindet **Gemeinsam**; deine Auswahl der Ordner bleibt für später erhalten. Ist kein Ordner angehakt, fehlt der Abschnitt ebenso. Ohne gemeinsamen Posteingang startet Franko im Posteingang deines ersten Kontos. Eine gemeinsame Rolle zeigt alle Ordner dieser Rolle aus den beteiligten Konten zusammen, nach Datum sortiert.

Welche Konten dazugehören, entscheidest du je Konto auf seiner Seite **Sonderordner** mit **Mails dieses Kontos auch unter „Gemeinsam“ zeigen** (anfangs an). Ein Konto, das nicht dazugehört, bleibt mit allen Ordnern im Ordnerbaum, nur unter **Gemeinsam** fehlen seine Mails. Daneben führt **Ordner unter Allgemein wählen** zur Seite **Allgemein**. Ist die gemeinsame Ansicht ausgeschaltet, ist der Haken gesperrt, und dort steht „Die gemeinsame Ansicht ist ausgeschaltet.“ mit dem Link **Unter Allgemein einschalten**.

## Ordner verwalten

Rechtsklick auf einen Ordner bietet: **Senden und empfangen**, **Neuer Unterordner …**, **Umbenennen …**, **Ordner löschen …**, **Abonnieren** bzw. **Abbestellen**, **Alle als gelesen markieren** und bei Spam und Papierkorb **Leeren …**. Name und neuer Name stehen direkt im Menü; Löschen und Leeren fragen vorher nach. **Alle als gelesen markieren** gibt es auch beim Rechtsklick auf das Konto: Dann gilt es für alle Ordner des Kontos auf einmal. In beiden Fällen holt **Rückgängig** in der Leiste unten genau die Mails zurück, die vorher ungelesen waren. Ordner hängst du per Drag & Drop im Baum um. Nicht abonnierte Ordner blendest du über Rechtsklick auf das Konto → **Alle Ordner anzeigen** ein; ein Häkchen zeigt, dass die Option an ist, ein zweiter Klick blendet sie wieder aus.
