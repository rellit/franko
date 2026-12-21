---
title: Formatiert schreiben
description: Wie der Modus „Formatiert“ funktioniert – Formatleiste, Schnellformat beim Tippen, Links, Bilder und Zwischenablage.
sidebar:
  order: 2
---

Im Modus **Formatiert** schreibst du direkt in der formatierten Ansicht: Was fett ist, siehst du fett, Bilder stehen im Text, Links sind unterstrichen. Formatieren kannst du über die Leiste über dem Text, mit Tastenkürzeln oder mit ein paar Zeichen beim Tippen.

![Verfassen-Fenster im Modus Formatiert mit Formatleiste, einem gewählten Bild und den Größen Klein, Mittel, Groß, Original](../../../assets/screens/franko-verfassen-formatiert-hell.png)

## Die Formatleiste

| Knopf | Wirkung | Kürzel |
| --- | --- | --- |
| **B** | Fett | Strg+B |
| *I* | Kursiv | Strg+I |
| U | Unterstrichen | Strg+U |
| Link | Link einfügen oder bearbeiten | Strg+K |
| **H** | Überschrift | |
| • | Aufzählung | |
| 1. | Nummerierte Liste | |
| “ | Zitat | |
| Bild | **Bild einfügen** | |

Mit einer Auswahl formatiert ein Knopf die Auswahl; ohne Auswahl gilt er für das, was du als Nächstes tippst. Die Knöpfe für Überschrift, Listen und Zitat wirken auf den ganzen Absatz – ein zweiter Klick macht ihn wieder zu einem normalen Absatz. In Listen rückt **Tab** einen Punkt ein, **Shift+Tab** wieder aus. **Enter** in einem leeren Listenpunkt beendet die Liste.

## Schnellformat beim Tippen

Wer lieber tippt als klickt, kann einige Markdown-Zeichen verwenden. Franko wandelt sie sofort um:

| Du tippst | Ergebnis |
| --- | --- |
| `**fett**` | **fett** |
| `*kursiv*` | *kursiv* |
| `- ` oder `* ` am Absatzanfang | Aufzählung |
| `1. ` am Absatzanfang | nummerierte Liste |
| `> ` am Absatzanfang | Zitat |
| `# ` am Absatzanfang | Überschrift |

Passt die Umwandlung nicht, macht **Strg+Z** sie rückgängig – die getippten Zeichen bleiben dann stehen.

## Links

**Strg+K** oder der Link-Knopf öffnet unter der Formatleiste eine Zeile für die Adresse. Mit einer Auswahl wird der markierte Text zum Link, sonst fügt Franko die Adresse selbst als Link ein. **Übernehmen** (oder Enter) setzt den Link, **Abbrechen** (oder Esc) schließt die Zeile. Steht der Cursor in einem Link, bearbeitest du ihn auf demselben Weg; **Link entfernen** macht wieder normalen Text daraus. Adressen ohne `https://` ergänzt Franko, eine Mailadresse wird zu einem `mailto:`-Link.

## Bilder

Bilder fügst du über den Knopf **Bild einfügen**, durch Ziehen aus dem Dateimanager oder aus der Zwischenablage ein (PNG, JPEG, GIF und WebP). Ein angeklicktes Bild bekommt einen Rahmen:

- Am **Griff** unten rechts ziehst du es größer oder kleiner; das Seitenverhältnis bleibt.
- Die Knöpfe **Klein**, **Mittel**, **Groß** und **Original** neben der Formatleiste setzen feste Breiten (240, 480 und 720 Pixel oder die Breite des Bilds). Dieselben Größen stehen im Kontextmenü unter **Bildgröße**.
- **Entf** oder die Rücktaste entfernt das gewählte Bild.

Neue Bilder starten in der Größe **Mittel**. Beim Senden rechnet Franko jedes Bild auf die doppelte gewählte Breite herunter (höchstens 1600 Pixel), damit es auf hochauflösenden Bildschirmen scharf bleibt, dreht Handyfotos richtig herum und entfernt Metadaten wie den Aufnahmeort.

## Kontextmenü

Ein Rechtsklick in den Text öffnet ein Menü mit **Ausschneiden**, **Kopieren**, **Einfügen** und **Link einfügen …** bzw. **Link bearbeiten …** und **Link entfernen**. Auf einem Bild bietet es zusätzlich die Größen an, auf einem falsch geschriebenen Wort zuerst die Vorschläge der [Rechtschreibprüfung](../rechtschreibung/).

## Zwischenablage

Kopierst du aus Franko, landet der Text formatiert und als reiner Text in der Zwischenablage – andere Programme nehmen sich die passende Fassung. Ein einzeln gewähltes Bild wird als Bild kopiert.

Beim Einfügen aus Browser, Textverarbeitung oder einer anderen Mail übernimmt Franko Absätze, Überschriften, Listen, Zitate, fett, kursiv, unterstrichen, durchgestrichen und Links. Schriftarten, Farben, Größen, Skripte und Bilder aus dem Internet fallen weg, damit deine Mail einheitlich aussieht. Ein Bild allein in der Zwischenablage (etwa ein Bildschirmfoto) fügt Franko als Bild ein.

## Was Empfänger bekommen

Franko verschickt formatierte Mails in zwei Fassungen: als HTML (so sieht sie in den meisten Programmen formatiert aus) und als reinen Text (für Programme, die kein HTML anzeigen). Bilder im Text gehen eingebettet mit, nicht als Anhang. Die HTML-Fassung enthält keine Bilder oder Schriften aus dem Internet.

## Nur Text oder Formatiert?

- **Nur Text** ist ideal für Mailinglisten, technische Kommunikation und alle, die sich das wünschen. Franko bricht lange Zeilen beim Versand so um, dass sie beim Empfänger wieder zusammenfließen (`format=flowed`).
- **Formatiert** eignet sich für Mails mit Listen, Hervorhebungen, Links oder Bildern.

Welcher Modus beim Öffnen eines neuen Fensters aktiv ist, stellst du pro [Identität](../identitaeten-und-signaturen/) ein. Wechselst du von **Formatiert** zu **Nur Text**, fällt die Formatierung weg und Bilder aus dem Text werden zu Anhängen. Wechselst du gleich wieder zurück, ohne etwas zu ändern, ist alles wie vorher.

Entwürfe aus Franko 0.9, die noch in Markdown geschrieben sind, öffnen sich formatiert und gehen genauso hinaus wie damals.

:::note
Schriftarten, Schriftgrößen, Farben und Tabellen bietet der Editor bewusst nicht an. Tabellen aus einer Mail, auf die du antwortest, bleiben im Zitat aber erhalten – siehe [Mails schreiben](../verfassen/#antworten-und-weiterleiten).
:::
