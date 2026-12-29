---
title: Die Oberfläche
description: Ordnerleiste, Aktionsleiste, Nachrichtenliste und Vorschau – und wie du das Layout an dich anpasst.
sidebar:
  order: 3
---

Franko besteht aus einem Fenster mit drei Bereichen und genau einer Aktionsleiste. Alles andere – Verfassen, einzelne Mails, Einstellungen – öffnet sich in eigenen Fenstern.

![Franko-Hauptfenster mit Ordnerleiste links, Liste in der Mitte und Vorschau rechts](../../../assets/screens/franko-hauptfenster-hell.png)

## Die Bereiche

**Ordnerleiste.** Hast du mehrere Konten, steht ganz oben **Gemeinsam** mit dem Posteingang aller Konten (dazu Gesendet und Entwürfe; einstellbar unter **Allgemein**, siehe [Der gemeinsame Posteingang](../../ordnen/sonderordner/#der-gemeinsame-posteingang)). Darunter folgt jedes Konto mit seiner Farbe, seinen [Sonderordnern](../../ordnen/sonderordner/) (Posteingang, Entwürfe, Gesendet, Archiv, Spam, Papierkorb) und den übrigen Ordnern. Zahlen zeigen ungelesene Mails. Ein Klick auf den Kontonamen klappt das Konto zu; dann steht die Zahl der ungelesenen Mails im Posteingang neben dem Namen. Hat ein Ordner Unterordner, klappt sie der Pfeil in seiner Zeile auf und zu (mit der Tastatur **→** und **←**); zugeklappt zählt die Zahl ihre ungelesenen Mails mit. Franko merkt sich, was zugeklappt ist, auch über den Neustart. Die Reihenfolge der Konten änderst du mit Rechtsklick auf den Kontonamen → **Nach oben** bzw. **Nach unten**. Ein kleines Ebenen-Symbol bedeutet: Hinter diesem Eintrag stehen mehrere Ordner auf dem Server. Zu lange Namen schneidet Franko ab, die Zahl bleibt sichtbar; die Einträge enden vor der Bildlaufleiste.

**Aktionsleiste.** Von links nach rechts: **Neu** · **Antworten**, **Allen antworten**, **Weiterleiten** · **Archivieren**, **Spam**, **Löschen** · deine eigenen [Verschiebe-Knöpfe](../../ordnen/verschiebe-knoepfe/) · **Gelesen umschalten**, **Markieren** · rechts die **Suche**. Ist das Fenster zu schmal, wandern die hinteren Knöpfe in das Menü **…**.

**Nachrichtenliste.** Eine Zeile pro Mail oder pro [Konversation](../../lesen/threads/). Ein Punkt in Akzentfarbe markiert Ungelesenes, ein Fähnchen markierte Mails, eine Büroklammer Anhänge. In gemeinsamen Ansichten zeigt ein farbiger Streifen links das Konto. Über der Liste sitzen die Schnellfilter **Ungelesen**, **Markiert** und **Anhang** und darunter die Zahl der Nachrichten, das Symbol **Senden und empfangen** (**F5**) und die Sortierung. Es holt neue Mails des gezeigten Ordners sofort und sendet, was im Postausgang nach einem Fehler wartet. Die Liste lädt nur die sichtbaren Zeilen aus dem lokalen Speicher – auch Ordner mit 100.000 Mails scrollen flüssig.

**Vorschau.** Zeigt die ausgewählte Mail mit Absender, Empfängern, Datum und Betreff. Hast du mehrere Mails ausgewählt, steht hier „12 Nachrichten ausgewählt“ mit den passenden Aktionen.

**Statusleiste.** Ganz unten steht, was Franko gerade tut – je Konto und Ordner, zum Beispiel „Privat: Posteingang: 1.500 von 4.200 neuen Mails“ beim ersten Abgleich oder „Privat: Archiv: Inhalte 20 von 50 werden geladen“, während Franko Mails für die Offline-Nutzung vorlädt. Öffnest du währenddessen eine Mail, deren Inhalt noch fehlt, holt Franko sie zuerst („Mail wird geladen …“). Läuft nichts, steht dort **Alles aktuell** mit der Uhrzeit des letzten Abgleichs. Probleme wie „Offline – Franko versucht es weiter“ oder „Anmeldung abgelehnt“ erscheinen dort ebenfalls, mit einem Warnsymbol.

**Fensterleiste.** Franko zeichnet seine Fensterleiste selbst. Minimieren, Maximieren und Schließen sitzen rechts oben in der Aktionsleiste; an einer leeren Stelle der Aktionsleiste oder im Kopf der Ordnerleiste (wo „Franko“ steht, über die ganze Breite) ziehst du das Fenster, ein Doppelklick dort maximiert es. Ein Rechtsklick dort öffnet das Fenstermenü des Systems. Ein schmaler Rahmen grenzt das Fenster von anderen ab; die Größe änderst du an diesen Rändern. Größe, Lage und ob das Fenster maximiert war, merkt sich Franko für den nächsten Start (unter Wayland bestimmt das System die Lage, unter Windows öffnet sich Franko immer auf dem Hauptbildschirm). Unter macOS bleiben die drei farbigen Knöpfe des Systems links oben. Lieber die Leiste deines Systems, etwa mit einem Tiling-Fenstermanager? Schalte **Fensterleiste des Systems verwenden** unter **Einstellungen → Darstellung** ein.

**Menüs.** Ein Rechtsklick auf eine Mail, einen Ordner oder ein Konto öffnet ein Kontextmenü. Ein Klick daneben schließt es nur – er wählt dabei nichts anderes aus. **Esc** schließt das Menü ebenfalls.

**Rückgängig-Leiste.** Nach jeder Aktion erscheint unten kurz eine Leiste wie „3 Nachrichten nach Archiv verschoben – Rückgängig“. Mehr dazu unter [Aktionen und Rückgängig](../../ordnen/aktionen/).

## Layout anpassen

Unter **Einstellungen → Darstellung**:

| Einstellung | Möglichkeiten |
| --- | --- |
| Ordnerleiste | **Links**, **Rechts**, **Ausgeblendet** |
| Abstand zwischen Konten | **Kein**, **Mittel**, **Groß** (in der Ordnerleiste zwischen dem letzten Ordner eines Kontos und dem Namen des nächsten) |
| Liste und Vorschau | **Nebeneinander**, **Untereinander**, **Nur Liste** |
| Listenzeilen | **Wie das Layout** (zweizeilig bei „Nebeneinander“, sonst einzeilig mit Spalten), **Zweizeilig**, **Einzeilig mit Spalten** |
| Dichte | **Komfortabel**, **Kompakt** (niedrigere Zeilen in Liste und Ordnerleiste) |
| Farbschema | wie das System, hell, dunkel |
| Sprache | wie das System, Deutsch, English |
| Fensterleiste des Systems verwenden | aus (Franko zeichnet sie), an |

Steht die Ordnerleiste **rechts** oder ist sie **ausgeblendet**, reicht die Aktionsleiste über die ganze Fensterbreite; Minimieren, Maximieren und Schließen bleiben oben rechts. **F9** blendet die Ordnerleiste aus und wieder ein – auf der Seite, auf der sie vorher stand. Den Eintrag dafür findest du auch im Menü **…** der Aktionsleiste; ist die Ordnerleiste ausgeblendet, stehen dort auch die **Einstellungen**.

Bei **Untereinander** steht die Vorschau unter der Liste und nutzt die ganze Breite. Bei **Nur Liste** gibt es keine Vorschau: Ein Klick wählt eine Mail nur aus (sie bleibt ungelesen), **Enter** oder ein Doppelklick öffnet sie im eigenen Fenster.

Die Trennlinien zwischen den Bereichen lassen sich mit der Maus ziehen – neben der Ordnerleiste (links von ihr, wenn sie rechts steht), rechts der Liste und bei **Untereinander** unter der Liste. Über einer Trennlinie wird der Mauszeiger zum Doppelpfeil, die Linie färbt sich in der Akzentfarbe. Franko merkt sich Breiten und Höhen.

![Franko im dunklen Farbschema mit eigener Fensterleiste oben rechts](../../../assets/screens/franko-hauptfenster-dunkel.png)

Einzeilige Listen zeigen Spaltenköpfe: **Absender**, **Betreff**, **Datum** und auf Wunsch **Ordner** und **Größe**. Ein Klick auf einen Spaltenkopf sortiert danach, ein zweiter Klick kehrt die Reihenfolge um. Ziehst du einen Spaltenkopf auf einen anderen, rückt die Spalte an dessen Stelle. Per Rechtsklick auf die Spaltenköpfe blendest du Spalten ein und aus; der **Betreff** bleibt immer sichtbar.

![Franko mit Ordnerleiste rechts und der Liste über der Vorschau, einzeilig mit Spalten](../../../assets/screens/franko-untereinander-hell.png)

## Mails in eigenen Fenstern

Ein **Doppelklick** oder **Enter** öffnet die ausgewählte Mail in einem eigenen Fenster – mit derselben Aktionsleiste wie das Hauptfenster (sie wirkt auf die Mail im Fenster) und Pfeilen für die vorherige und nächste Mail. Du kannst mehrere solcher Fenster gleichzeitig offen haben.

## Tastatur

Mit **Tab** wechselst du zwischen Ordnerleiste, Liste und Vorschau. In Liste und Baum bewegst du dich mit den Pfeiltasten. In Fenstern mit Eingabefeldern – **Einstellungen**, **Konto hinzufügen**, Verfassen – springt **Tab** zum nächsten Feld und **Shift+Tab** zum vorigen; nach dem letzten Feld geht es wieder beim ersten los. Alle Kürzel stehen unter [Tastenkürzel](../../referenz/tastenkuerzel/).

## Hilfe und „Über Franko“

**F1** öffnet die Hilfe zu dem Fenster, in dem du gerade bist – in den Einstellungen zur aktuellen Seite. **Hilfe** und **Über Franko** stehen unten in der Navigation der [Einstellungen](../../referenz/einstellungen/), die Kürzel unter **Einstellungen → Tastenkürzel**. **Über Franko** zeigt Version, Commit, Build-Datum, Plattform und Grafik; der Reiter **Info** nennt Version, Build und Commit noch einmal untereinander. **Diagnose kopieren** legt diese Angaben für einen Fehlerbericht in die Zwischenablage. Siehe auch [Lizenzen](../../ueber/lizenzen/).
