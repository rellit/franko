---
title: Mails lesen
description: Mails in der Vorschau und im eigenen Fenster lesen, HTML oder Text, Anhänge, Details und Quelltext.
sidebar:
  order: 1
---

Klicke eine Mail in der Liste an, und die Vorschau zeigt sie sofort – Franko lädt sie aus dem lokalen Speicher, auch ohne Netz. Mails, die älter sind als der eingestellte Vorab-Zeitraum, holt Franko beim ersten Öffnen vom Server.

## Der Mailkopf

Oben stehen **Von**, **An**, **Cc**, **Datum** und **Betreff**, dazu ein Chip mit dem Konto. Bei signierten oder verschlüsselten Mails zeigt ein Siegel bzw. Schloss das Ergebnis der Prüfung (siehe [Verschlüsselung und Signaturen](../../sicherheit/verschluesselung/)).

Rechts im Kopf sitzt ein unauffälliges **…** (**Weitere Ansichten**). Ein Klick öffnet ein kleines Menü:

- **Als Text anzeigen** bzw. **Als HTML anzeigen** wechselt die Fassung dieser Mail (nur bei Mails mit HTML-Fassung, siehe unten).
- **Details anzeigen** klappt alle Kopfzeilen der Mail auf (z. B. `Received`, `Message-ID`).
- **Quelltext anzeigen** zeigt die Mail genau so, wie sie auf dem Server liegt. Praktisch, um Zustellprobleme oder verdächtige Mails zu untersuchen. **Als Datei speichern** legt die Rohmail unverändert als `.eml`-Datei ab; bei sehr großen Mails (über 1 MB) zeigt die Ansicht nur den Anfang.
- **Im eigenen Fenster öffnen** (nur in der Vorschau).

**Details ausblenden** bzw. **Quelltext ausblenden** im selben Menü führt zurück zum Text. Ein Klick daneben oder **Esc** schließt das Menü. Sehr lange Namen und Adressen schneidet Franko im Kopf ab.

## HTML oder Text

Viele Mails enthalten zwei Fassungen: eine formatierte (HTML) und eine reine Textfassung. Franko zeigt standardmäßig die HTML-Fassung. Mit **Als Text anzeigen** bzw. **Als HTML anzeigen** im Menü **…** des Mailkopfs wechselst du für diese Mail; die Vorgabe änderst du unter **Einstellungen → Lesen → Bevorzugte Fassung** (*HTML* oder *Nur Text*). Den Eintrag gibt es nur bei Mails, die überhaupt eine HTML-Fassung haben.

HTML-Mails zeigt Franko immer **ohne Skripte, Formulare und eingebettete Seiten**, auf weißem Grund – so, wie die meisten Absender sie gestaltet haben. Bilder und andere Inhalte aus dem Internet lädt es erst nach deiner Freigabe – siehe [Bilder und Datenschutz](../bilder-und-datenschutz/). Bilder, die in der Mail selbst stecken (etwa ein Logo), erscheinen an ihrer Stelle im Text und nicht noch einmal in der Anhangleiste; in der Textfassung stehen sie dort als normale Anhänge.

Ist eine HTML-Mail breiter als der Platz in der Vorschau oder im Mailfenster – etwa ein Newsletter mit fester Breite oder ein sehr langes Wort –, schneidet Franko sie nicht ab: Am unteren Rand erscheint eine waagerechte Bildlaufleiste. Du verschiebst die Mail mit ihrem Griff, mit **Shift+Mausrad** oder durch seitliches Wischen auf dem Touchpad. Viele Newsletter stellen sich für schmale Bildschirme um. Gelingt das nicht, zeigt Franko die Mail in ihrer üblichen Breite mit Bildlaufleiste, statt Teile davon zu verlieren.

Lässt sich eine HTML-Mail ausnahmsweise nicht darstellen, zeigt Franko mit einem kurzen Hinweis die Textfassung.

Reine Textmails zeigt Franko in einer Proportionalschrift oder, wenn du das unter **Einstellungen → Lesen** einstellst, in einer Schrift mit fester Zeichenbreite. Zitierte Passagen (Zeilen mit `>`) sind je nach Ebene farbig abgesetzt, Links sind anklickbar.

## Links

Fährst du mit der Maus über einen Link, steht das tatsächliche Ziel unten in der Statuszeile. So erkennst du, ob ein Link wirklich dorthin führt, wo der Text es verspricht. Ein Klick öffnet den Link in deinem Standardbrowser; bei einer E-Mail-Adresse öffnet Franko eine neue Mail an sie.

## Text markieren und kopieren

Text in einer Mail markierst du wie gewohnt mit der Maus – im Mailtext (HTML und Text), im Mailkopf (Betreff, Absender, Datum), in den Details (**Details anzeigen**), im Quelltext (**Quelltext anzeigen**) und in den Mails einer Konversation.

- **Ziehen** markiert, auch über mehrere Absätze und Zitatebenen hinweg. **Doppelklick** markiert ein Wort, **Dreifachklick** einen Absatz, **Shift+Klick** erweitert die Markierung bis zur angeklickten Stelle.
- **Strg+C** (macOS: **Cmd+C**) kopiert die Markierung. Ein **Rechtsklick** auf die Markierung öffnet ein Menü mit **Kopieren**.
- **Strg+A** markiert den ganzen Mailtext, wenn du vorher in den Text geklickt hast. Sonst wählt Strg+A wie gewohnt alle Mails der Liste aus.
- Ein Klick daneben hebt die Markierung auf. Ein einfacher Klick auf einen Link öffnet ihn weiterhin; beginnst du auf einem Link zu ziehen, markierst du stattdessen.
- Zitate kopiert Franko als schlichten Text, ohne die Zeichen `>` davor.
- Unter Linux landet die Markierung außerdem in der Auswahl, die du mit der mittleren Maustaste einfügst.

In der HTML-Fassung erscheint die Markierung immer hellblau, weil die Mail auf weißem Grund steht.

## Anhänge

Anhänge stehen in einer Leiste unter dem Mailkopf, jeweils mit Name und Größe. Bilder (PNG, JPEG, GIF, WebP) zeigen eine kleine Vorschau, sobald die Mail geladen ist. Ab drei Anhängen fasst Franko sie zu einem Knopf mit Anzahl und Gesamtgröße zusammen, etwa **3 Anhänge**; ein Klick klappt sie untereinander auf.

- **Klick** auf einen Anhang öffnet ihn mit dem passenden Programm deines Systems.
- Das **Pfeilsymbol** daneben (**Speichern unter …**) speichert einen Anhang.
- **Alle speichern** speichert alle Anhänge in einen Ordner; gibt es dort schon eine Datei gleichen Namens, hängt Franko „(2)“ an, statt sie zu überschreiben.

Gespeicherte Anhänge sind byte-genau die Originaldateien. Große Mails mit Anhängen lädt Franko erst vom Server, wenn du sie öffnest. Anhänge aus Franko auf den Desktop zu ziehen, ist in Version 1 nicht möglich; nutze **Speichern unter …**.

Weitergeleitete Mails im Anhang (Typ `message/rfc822`) zeigt Franko unter dem Text als eingebettete Mail; ein Klick auf die Zeile „Weitergeleitete Nachricht“ klappt sie auf und zu. Kalendereinladungen (`.ics`) erscheinen als normaler Anhang. Auch `winmail.dat` aus Outlook bleibt ein normaler Anhang.

## Gelesen und markiert

Eine Mail gilt als gelesen, sobald du sie in der Vorschau öffnest. Unter **Einstellungen → Lesen** stellst du **Nach 2 Sekunden** oder **Nach 5 Sekunden** ein oder schaltest das automatische Markieren mit **Nie automatisch** ab. Auch der Knopf **Gelesen** in der Aktionsleiste schaltet den Status um. **M** schaltet gelesen/ungelesen um, **S** setzt oder entfernt die Markierung (Fähnchen). Der Status wird mit dem Server abgeglichen und ist auf allen deinen Geräten gleich.

## Im eigenen Fenster lesen

**Doppelklick** oder **Enter** öffnet die Mail in einem eigenen Fenster. Dort hast du dieselbe Aktionsleiste wie im Hauptfenster, samt deinen Verschiebe-Knöpfen, und sie wirkt auf die Mail im Fenster; mit **Vorherige Mail** und **Nächste Mail** oben (oder **↑** und **↓**) blätterst du in der Reihenfolge, die die Liste beim Öffnen hatte. **Esc** schließt das Fenster.

## Sortieren und filtern

Über der Liste wählst du die Sortierung (**Datum**, **Absender**, **Betreff**, **Größe**); der Pfeil daneben kehrt die Reihenfolge um. Datum und Größe beginnen mit der neuesten bzw. größten Mail, Absender und Betreff alphabetisch – beim Betreff ohne „Re:“, „AW:“ oder „Fwd:“ davor. Die Schnellfilter **Ungelesen**, **Markiert** und **Anhang** lassen sich kombinieren; **Alle** hebt sie auf. Zum Suchen siehe [Suche](../../ordnen/suche/).
