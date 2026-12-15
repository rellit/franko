---
title: Mails lesen
description: Mails in der Vorschau und im eigenen Fenster lesen, HTML oder Text, Anhänge, Details und Quelltext.
sidebar:
  order: 1
---

Klicke eine Mail in der Liste an, und die Vorschau zeigt sie sofort – Franko lädt sie aus dem lokalen Speicher, auch ohne Netz. Mails, die älter sind als der eingestellte Vorab-Zeitraum, holt Franko beim ersten Öffnen vom Server.

## Der Mailkopf

Oben stehen **Von**, **An**, **Cc**, **Datum** und **Betreff**, dazu ein Chip mit dem Konto. Bei signierten oder verschlüsselten Mails zeigt ein Siegel bzw. Schloss das Ergebnis der Prüfung (siehe [Verschlüsselung und Signaturen](../../sicherheit/verschluesselung/)).

- **Details** klappt alle Kopfzeilen der Mail auf (z. B. `Received`, `Message-ID`).
- **Quelltext** zeigt die Mail genau so, wie sie auf dem Server liegt. Praktisch, um Zustellprobleme oder verdächtige Mails zu untersuchen.

## HTML oder Text

Viele Mails enthalten zwei Fassungen: eine formatierte (HTML) und eine reine Textfassung. Franko zeigt standardmäßig die HTML-Fassung. Mit dem Umschalter **HTML / Text** im Mailkopf wechselst du für diese Mail; die Vorgabe änderst du unter **Einstellungen → Lesen**.

HTML-Mails zeigt Franko immer **ohne Skripte, Formulare und eingebettete Seiten**. Bilder und andere Inhalte aus dem Internet lädt es erst nach deiner Freigabe – siehe [Bilder und Datenschutz](../bilder-und-datenschutz/).

Reine Textmails zeigt Franko in einer Proportionalschrift oder, wenn du das unter **Einstellungen → Lesen** einstellst, in einer Schrift mit fester Zeichenbreite. Zitierte Passagen (Zeilen mit `>`) sind je nach Ebene farbig abgesetzt, Links sind anklickbar.

## Links

Fährst du mit der Maus über einen Link, steht das tatsächliche Ziel unten in der Statuszeile. So erkennst du, ob ein Link wirklich dorthin führt, wo der Text es verspricht. Ein Klick öffnet den Link in deinem Standardbrowser.

## Anhänge

Anhänge stehen in einer Leiste unter dem Mailkopf, Bilder mit kleiner Vorschau.

- **Klick** auf einen Anhang öffnet ihn mit dem passenden Programm deines Systems.
- **Speichern unter …** im Kontextmenü speichert einen Anhang.
- **Alle speichern** speichert alle Anhänge in einen Ordner.

Anhänge lädt Franko erst, wenn du sie öffnest oder speicherst. Anhänge aus Franko auf den Desktop zu ziehen, ist in Version 1 nicht möglich; nutze **Speichern unter …**.

Weitergeleitete Mails im Anhang (Typ `message/rfc822`) zeigt Franko als eingebettete Mail zum Aufklappen; per Doppelklick öffnest du sie in einem eigenen Fenster. Kalendereinladungen (`.ics`) erscheinen als normaler Anhang. Auch `winmail.dat` aus Outlook bleibt ein normaler Anhang.

## Gelesen und markiert

Eine Mail gilt als gelesen, sobald du sie in der Vorschau öffnest. Unter **Einstellungen → Lesen** kannst du eine kurze Verzögerung einstellen oder das automatische Markieren abschalten. **M** schaltet gelesen/ungelesen um, **S** setzt oder entfernt die Markierung (Fähnchen). Der Status wird mit dem Server abgeglichen und ist auf allen deinen Geräten gleich.

## Im eigenen Fenster lesen

**Doppelklick** oder **Enter** öffnet die Mail in einem eigenen Fenster. Dort hast du dieselben Aktionen wie im Hauptfenster; mit den Pfeilen oben blätterst du zur vorherigen oder nächsten Mail der Liste.

## Sortieren und filtern

Über der Liste wählst du die Sortierung (**Datum**, **Absender**, **Betreff**, **Größe**) und die Schnellfilter **Ungelesen**, **Markiert** und **Mit Anhang**. Zum Suchen siehe [Suche](../../ordnen/suche/).
