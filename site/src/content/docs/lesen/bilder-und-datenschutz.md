---
title: Bilder und Datenschutz
description: Warum Franko Bilder aus dem Internet blockiert und wie du sie freigibst.
sidebar:
  order: 3
---

Viele HTML-Mails, vor allem Newsletter, laden Bilder aus dem Internet nach. Das ist mehr als Dekoration: Ein winziges, unsichtbares Bild mit einer persönlichen Adresse verrät dem Absender, **dass**, **wann** und oft **wo** du die Mail geöffnet hast. Deshalb lädt Franko solche externen Inhalte standardmäßig **nicht**.

Bilder, die in der Mail selbst stecken (etwa ein Logo in der Signatur), zeigt Franko immer an – sie verraten nichts.

## Bilder für eine Mail freigeben

Enthält eine Mail externe Inhalte, erscheint über ihr die Leiste „Externe Inhalte wurden blockiert.“ mit drei Möglichkeiten:

- **Einmal laden** – nur für diese Mail, jetzt.
- **Immer für diesen Absender** – künftig automatisch bei Mails von dieser Adresse.
- **Immer für diese Domain** – künftig automatisch bei allen Absendern dieser Domain (z. B. alle Adressen `@beispiel.de`).

Deine Freigaben verwaltest du unter **Einstellungen → Lesen → Freigegebene Absender**; das Kreuz neben einem Eintrag nimmt die Freigabe zurück. Domains stehen dort mit vorangestelltem `@`.

## Die Grundeinstellung

Unter **Einstellungen → Lesen → Externe Inhalte**:

| Einstellung | Wirkung |
| --- | --- |
| **Nie automatisch** (Standard) | Automatisch nur für Absender und Domains, die du über die Leiste freigegeben hast; sonst nur über die Leiste |
| **Vertrauenswürdige Absender** | Zusätzlich automatisch für Adressen, an die du selbst schon geschrieben hast (Franko sieht dazu in deinen Gesendet-Ordnern nach) |
| **Immer** | Automatisch für alle Mails – außer Spam |

Im **Spam** lädt Franko nie automatisch, egal was eingestellt oder freigegeben ist; über die Leiste geht es trotzdem.

Eine eigene Einstellung pro Konto folgt mit der Kontenverwaltung; bis dahin gilt die Grundeinstellung für alle Konten.

## Was Franko sonst für dich tut

- Externe Inhalte werden ohne Cookies, ohne Herkunftsangabe (Referrer) und ohne Kennung des Programms (User-Agent) abgerufen – mit Zeitlimit und höchstens 8 MB je Inhalt.
- Skripte, Formulare und eingebettete Webseiten in Mails werden nie ausgeführt.
- Das tatsächliche Ziel eines Links steht in der Statuszeile, bevor du klickst.
