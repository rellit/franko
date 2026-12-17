---
title: Lizenzen
description: Unter welcher Lizenz Franko steht und welche Komponenten es nutzt.
sidebar:
  order: 2
---

## Franko

Franko steht unter der **MIT-Lizenz**. Du darfst Franko kostenlos nutzen, kopieren, verändern und weitergeben – auch in eigenen Produkten –, solange der Lizenzhinweis erhalten bleibt. Den vollständigen Text findest du in der Datei [`LICENSE`](https://github.com/rellit/franko/blob/main/LICENSE) und im Dialog **Über Franko**.

## Verwendete Komponenten

Franko baut auf vielen Open-Source-Bibliotheken auf. Damit Franko selbst frei unter MIT weitergegeben werden kann, verwendet es nur Komponenten mit **freizügigen Lizenzen**:

| Lizenz | Verwendung |
| --- | --- |
| MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, 0BSD, Unicode-3.0 und vergleichbare | Programmbibliotheken |
| Mozilla Public License 2.0 (nur nach Freigabe, Dateiebene) | Stylo, der CSS-Teil der HTML-Darstellung |
| SIL Open Font License 1.1 | Schrift Inter |
| ISC | Icons von Lucide |

Komponenten unter Lizenzen mit Weitergabepflichten (GPL, LGPL, AGPL) sind ausgeschlossen. Deshalb bringt Franko zum Beispiel keine eigenen Rechtschreib-Wörterbücher mit, sondern nutzt die deines Systems.

Bei jedem Build prüft ein Werkzeug automatisch alle Komponenten und bricht ab, sobald eine unpassende Lizenz auftaucht. Dasselbe Werkzeug erzeugt die vollständige Liste, die du im Programm siehst.

## Die Liste im Programm

Öffne **Über Franko** und wechsle zum Reiter **Lizenzen**. Dort stehen alle enthaltenen Komponenten mit Version und Lizenz, oben eine Zusammenfassung je Lizenz. Du kannst die Liste durchsuchen und nach Lizenz filtern; ein Klick zeigt den vollständigen Lizenztext.

![Über-Franko-Dialog mit Lizenzliste](../../../assets/screens/franko-about-hell.png)
