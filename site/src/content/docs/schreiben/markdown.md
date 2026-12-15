---
title: Formatiert schreiben (Markdown)
description: Wie der Modus „Formatiert“ funktioniert und welche Markdown-Schreibweisen Franko versteht.
sidebar:
  order: 2
---

Im Modus **Formatiert** schreibst du Text mit einfacher Auszeichnung. Du kannst dafür die kleine Formatleiste über dem Text benutzen oder die Zeichen direkt tippen – Franko versteht **Markdown**, eine verbreitete, gut lesbare Schreibweise. Das Ergebnis siehst du schon beim Schreiben hervorgehoben.

## Was Empfänger bekommen

Franko verschickt formatierte Mails in zwei Fassungen: als HTML (so sieht sie in den meisten Programmen formatiert aus) und als reinen Text (für Programme, die kein HTML anzeigen). Beide entstehen aus deinem Markdown-Text. Die HTML-Fassung enthält keine Bilder oder Schriften aus dem Internet.

## Schreibweisen

| Du schreibst | Ergebnis | Leiste / Kürzel |
| --- | --- | --- |
| `**fett**` | **fett** | Strg+B |
| `*kursiv*` | *kursiv* | Strg+I |
| `~~durchgestrichen~~` | ~~durchgestrichen~~ | |
| `[Text](https://beispiel.de)` | [Text](https://beispiel.de) | Strg+K |
| `- Punkt` | Aufzählung | |
| `1. Punkt` | nummerierte Liste | |
| `> zitiert` | Zitat | |
| `` `Code` `` | `Code` | |
| `# Überschrift` | Überschrift | |

Eine leere Zeile beginnt einen neuen Absatz. Eine Webadresse wie `https://beispiel.de` wird automatisch zum Link.

Code-Blöcke setzt du zwischen zwei Zeilen mit drei Backticks:

````md
```
cargo run --release
```
````

## Nur Text oder Formatiert?

- **Nur Text** ist ideal für Mailinglisten, technische Kommunikation und alle, die sich das wünschen. Franko bricht lange Zeilen beim Versand so um, dass sie beim Empfänger wieder zusammenfließen (`format=flowed`).
- **Formatiert** eignet sich für Mails mit Listen, Hervorhebungen oder Links.

Welcher Modus beim Öffnen eines neuen Fensters aktiv ist, stellst du pro [Identität](../identitaeten-und-signaturen/) ein. Wechselst du von Formatiert zu Nur Text, bleiben die Markdown-Zeichen als normaler Text stehen.

:::note
Einen vollwertigen Editor, der Mails wie eine Textverarbeitung gestaltet (Schriftarten, Farben, Tabellen), hat Franko in Version 1 nicht.
:::
