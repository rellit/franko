---
title: Die Oberfläche
description: Ordnerleiste, Aktionsleiste, Nachrichtenliste und Vorschau – und wie du das Layout an dich anpasst.
sidebar:
  order: 3
---

Franko besteht aus einem Fenster mit drei Bereichen und genau einer Aktionsleiste. Alles andere – Verfassen, einzelne Mails, Einstellungen – öffnet sich in eigenen Fenstern.

![Franko-Hauptfenster mit Ordnerleiste links, Liste in der Mitte und Vorschau rechts](../../../assets/screens/franko-hauptfenster-hell.png)

## Die Bereiche

**Ordnerleiste.** Hast du mehrere Konten, steht ganz oben **Gemeinsam** mit dem Posteingang aller Konten (dazu Gesendet und Entwürfe). Darunter folgt jedes Konto mit seiner Farbe, seinen [Sonderordnern](../../ordnen/sonderordner/) (Posteingang, Entwürfe, Gesendet, Archiv, Spam, Papierkorb) und den übrigen Ordnern. Zahlen zeigen ungelesene Mails. Ein Klick auf den Kontonamen klappt das Konto zu; dann steht die Zahl der ungelesenen Mails im Posteingang neben dem Namen. Ein kleines Ebenen-Symbol bedeutet: Hinter diesem Eintrag stehen mehrere Ordner auf dem Server.

**Aktionsleiste.** Von links nach rechts: **Neu** · **Antworten**, **Allen antworten**, **Weiterleiten** · **Archivieren**, **Spam**, **Löschen** · deine eigenen [Verschiebe-Knöpfe](../../ordnen/verschiebe-knoepfe/) · **Gelesen umschalten**, **Markieren** · rechts die **Suche**. Ist das Fenster zu schmal, wandern die hinteren Knöpfe in das Menü **…**.

**Nachrichtenliste.** Eine Zeile pro Mail oder pro [Konversation](../../lesen/threads/). Ein Punkt in Akzentfarbe markiert Ungelesenes, ein Fähnchen markierte Mails, eine Büroklammer Anhänge. In gemeinsamen Ansichten zeigt ein farbiger Streifen links das Konto. Über der Liste sitzen die Schnellfilter **Ungelesen**, **Markiert** und **Anhang** und darunter die Sortierung. Die Liste lädt nur die sichtbaren Zeilen aus dem lokalen Speicher – auch Ordner mit 100.000 Mails scrollen flüssig.

**Vorschau.** Zeigt die ausgewählte Mail mit Absender, Empfängern, Datum und Betreff. Hast du mehrere Mails ausgewählt, steht hier „12 Nachrichten ausgewählt“ mit den passenden Aktionen.

**Statusleiste.** Ganz unten steht, was Franko gerade tut – je Konto und Ordner, zum Beispiel „Privat: Posteingang: 1.500 von 4.200 neuen Mails“ beim ersten Abgleich oder „Privat: Archiv: Inhalte 20 von 50 werden geladen“, während Franko Mails für die Offline-Nutzung vorlädt. Öffnest du währenddessen eine Mail, deren Inhalt noch fehlt, holt Franko sie zuerst („Mail wird geladen …“). Läuft nichts, steht dort **Alles aktuell** mit der Uhrzeit des letzten Abgleichs. Probleme wie „Offline – Franko versucht es weiter“ oder „Anmeldung abgelehnt“ erscheinen dort ebenfalls, mit einem Warnsymbol.

**Fensterleiste.** Franko zeichnet seine Fensterleiste selbst. Minimieren, Maximieren und Schließen sitzen rechts oben in der Aktionsleiste; an einer leeren Stelle der Aktionsleiste oder über der Ordnerleiste ziehst du das Fenster, ein Doppelklick dort maximiert es. Ein Rechtsklick dort öffnet das Fenstermenü des Systems. Ein schmaler Rahmen grenzt das Fenster von anderen ab; die Größe änderst du an diesen Rändern. Unter macOS bleiben die drei farbigen Knöpfe des Systems links oben. Lieber die Leiste deines Systems, etwa mit einem Tiling-Fenstermanager? Schalte **Fensterleiste des Systems verwenden** unter **Einstellungen → Darstellung** ein.

**Menüs.** Ein Rechtsklick auf eine Mail, einen Ordner oder ein Konto öffnet ein Kontextmenü. Ein Klick daneben schließt es nur – er wählt dabei nichts anderes aus. **Esc** schließt das Menü ebenfalls.

**Rückgängig-Leiste.** Nach jeder Aktion erscheint unten kurz eine Leiste wie „3 Nachrichten nach Archiv verschoben – Rückgängig“. Mehr dazu unter [Aktionen und Rückgängig](../../ordnen/aktionen/).

## Layout anpassen

Unter **Einstellungen → Darstellung**:

| Einstellung | Möglichkeiten |
| --- | --- |
| Ordnerleiste | links, rechts, ausgeblendet |
| Liste und Vorschau | nebeneinander, untereinander, nur Liste |
| Listenzeilen | zweizeilig (Standard bei „nebeneinander“) oder einzeilig mit Spalten (Standard bei „untereinander“) |
| Dichte | komfortabel, kompakt |
| Farbschema | wie das System, hell, dunkel |
| Sprache | wie das System, Deutsch, English |
| Fensterleiste des Systems verwenden | aus (Franko zeichnet sie), an |

Die Trennlinien zwischen den Bereichen lassen sich mit der Maus ziehen – etwa rechts der Ordnerleiste und rechts der Liste. Über einer Trennlinie wird der Mauszeiger zum Doppelpfeil, die Linie färbt sich in der Akzentfarbe. Franko merkt sich Breiten und Höhen.

![Franko im dunklen Farbschema mit eigener Fensterleiste oben rechts](../../../assets/screens/franko-hauptfenster-dunkel.png)

Im einzeiligen Listenlayout kannst du per Rechtsklick auf die Spaltenköpfe Spalten ein- und ausblenden (z. B. **Ordner**, **Größe**) und sie per Drag & Drop umsortieren. Ein Klick auf einen Spaltenkopf sortiert danach.

## Mails in eigenen Fenstern

Ein **Doppelklick** oder **Enter** öffnet die ausgewählte Mail in einem eigenen Fenster – mit eigener Aktionsleiste und Pfeilen für die vorherige und nächste Mail. Du kannst mehrere solcher Fenster gleichzeitig offen haben.

## Tastatur

Mit **Tab** wechselst du zwischen Ordnerleiste, Liste und Vorschau. In Liste und Baum bewegst du dich mit den Pfeiltasten. In Fenstern mit Eingabefeldern – **Einstellungen**, **Konto hinzufügen**, Verfassen – springt **Tab** zum nächsten Feld und **Shift+Tab** zum vorigen; nach dem letzten Feld geht es wieder beim ersten los. Alle Kürzel stehen unter [Tastenkürzel](../../referenz/tastenkuerzel/).
