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

## Zuordnung ändern

Öffne **Einstellungen → Sonderordner** (oder Rechtsklick auf ein Konto → **Sonderordner …**) und wähle das Konto.

![Einstellungsseite Sonderordner mit Checkboxen und Standardziel](../../../assets/screens/franko-sonderordner.png)

Für jede Rolle siehst du alle infrage kommenden Ordner mit ihrer Herkunft („Server“ oder „Vorschlag“):

- **Haken** = der Ordner gehört zur Rolle, seine Mails werden angezeigt.
- **Runder Knopf** = dieser Ordner ist das Standardziel.
- Mit **Ordner hinzufügen** ordnest du einen beliebigen weiteren Ordner zu.

Ordner, die einer Rolle zugeordnet sind, zeigt Franko nicht noch einmal im normalen Ordnerbaum, damit nichts doppelt steht. Das kannst du in derselben Einstellung abschalten.

### Auch am Server festlegen

Unterstützt dein Server es, bietet die Seite die Option **Standardziele auch am Server markieren**. Dann kennzeichnet Franko die gewählten Ordner auf dem Server als Sonderordner. **Achtung:** Das ändert auch das Verhalten deiner anderen Mailprogramme (z. B. auf dem Handy), die diese Kennzeichnung lesen. Deshalb ist die Option standardmäßig aus.

## Der gemeinsame Posteingang

Ganz oben im Ordnerbaum steht **Gemeinsam** mit dem **Posteingang** aller Konten. Jede Zeile trägt links den Farbstreifen ihres Kontos. Aktionen wirken immer im richtigen Konto: Ein Klick auf **Spam** verschiebt jede Mail in den Spam-Ordner **ihres eigenen** Kontos.

Welche Rollen außer dem Posteingang unter **Gemeinsam** erscheinen (z. B. Gesendet oder Entwürfe aller Konten), wählst du unter **Einstellungen → Sonderordner → Gemeinsame Ansicht**.

## Ordner verwalten

Rechtsklick auf einen Ordner bietet: **Neuer Unterordner**, **Umbenennen**, **Löschen**, **Abonnieren** bzw. **Abbestellen**, **Alle als gelesen markieren** und bei Spam und Papierkorb **Leeren**. Ordner hängst du per Drag & Drop im Baum um. Nicht abonnierte Ordner blendest du über Rechtsklick auf das Konto → **Alle Ordner anzeigen** ein.
