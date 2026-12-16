---
title: Mails schreiben
description: Neue Mails, Antworten und Weiterleitungen im Verfassen-Fenster.
sidebar:
  order: 1
---

**Neu** (Strg+N, macOS: Cmd+N) öffnet ein leeres Verfassen-Fenster. Du kannst mehrere davon gleichzeitig offen haben.

![Verfassen-Fenster einer Antwort mit Absender, Empfänger-Chip, Formatleiste, Signatur über dem Zitat und Signaturauswahl unten](../../../assets/screens/franko-verfassen-hell.png)

## Die Felder

**Von.** Wähle, mit welcher Adresse du schreibst. Jede Absenderadresse ist eine [Identität](../identitaeten-und-signaturen/) und trägt die Farbe ihres Kontos. Vorgewählt ist das Konto des Ordners, in dem du gerade bist.

**An, Cc, Bcc.** Tippe einen Namen oder eine Adresse; Franko schlägt zuerst deine [Kontakte](../kontakte/) vor, dann Adressen, die schon in deinen Mails vorkamen. Mit **Enter**, **Komma** oder **Tab** wird daraus ein Chip. Einen Chip entfernst du mit dem Kreuz oder der Rücktaste. **Cc** und **Bcc** klappst du bei Bedarf auf.

:::note
Alle Vorschläge bleiben auf deinem Rechner. Kontakte und gesehene Adressen verlassen ihn nie.
:::

**Betreff** und **Text.** Der Editor kennt zwei Modi, die du oben umschaltest:

- **Nur Text** – reiner Text ohne Formatierung.
- **Formatiert** – fett, kursiv, Listen, Links und Zitate über eine kleine Leiste oder per [Markdown](../markdown/).

## Anhänge

Klicke auf **Anhängen** oder ziehe Dateien aus dem Dateimanager ins Fenster (unter Wayland geht Ziehen nicht – nimm dort den Knopf). Anhänge stehen mit Name und Größe in einer Leiste unter dem Text; das Kreuz entfernt einen. Dateinamen mit Umlauten kommen beim Empfänger unverändert an. Ist die Mail größer, als dein Server annimmt, warnt Franko dich vor dem Senden.

## Antworten und Weiterleiten

| Aktion | Kürzel | Was passiert |
| --- | --- | --- |
| **Antworten** | Strg+R | An den Absender (bzw. die Antwortadresse), Original als Zitat |
| **Allen antworten** | Strg+Shift+R | Zusätzlich an alle Empfänger außer dir selbst |
| **Weiterleiten** | Strg+L | Original im Text unter „Weitergeleitete Nachricht“, samt seinen Anhängen; mit dem Umschalter **Im Text / Als Anhang** oben im Fenster auch als Anhang – dann bleibt die Original-Mail unverändert |

Beim Antworten wählt Franko automatisch die Identität, an die die ursprüngliche Mail ging. Ob dein Text über oder unter dem Zitat steht, legst du pro Identität fest.

## Vor dem Senden

Franko weist dich auf zwei häufige Versehen hin:

- Der **Betreff ist leer**.
- Im Text steht „Anhang“, „angehängt“ oder „attached“, aber es ist **keine Datei angehängt**.

Die Hinweise erscheinen über dem Betreff. Mit **Trotzdem senden** schickst du die Mail so ab; änderst du vorher noch etwas, prüft Franko beim nächsten Senden erneut. Fehlt ein Empfänger oder ist eine Adresse ungültig (der Chip ist dann gelb), sendet Franko nicht.

## Senden

**Senden** (Strg+Enter, macOS: Cmd+Enter) verschickt die Mail und legt eine Kopie in **Gesendet** ab. Ohne Verbindung landet sie im Postausgang und geht automatisch raus, sobald der Server erreichbar ist. Details unter [Entwürfe und Postausgang](../entwuerfe-und-postausgang/).

Wer gern noch einmal nachdenkt: Unter **Einstellungen → Schreiben → Senden verzögern** stellst du ein paar Sekunden Wartezeit ein, in denen du das Senden rückgängig machen kannst.

## Fenster schließen

Schließt du ein Verfassen-Fenster, in dem schon etwas steht, fragt Franko nach: **Entwurf behalten** legt den Entwurf im Ordner Entwürfe ab, **Verwerfen** löscht ihn, **Weiter schreiben** lässt das Fenster offen. Ein leeres Fenster schließt ohne Rückfrage. Esc entspricht dem Schließen.

## Signieren und verschlüsseln

Mit den Schaltern **Signieren** und **Verschlüsseln** in der Kopfzeile schützt du die Mail per S/MIME oder OpenPGP. Mehr dazu unter [Verschlüsselung und Signaturen](../../sicherheit/verschluesselung/).
