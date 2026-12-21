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
- **Formatiert** – du schreibst direkt in der formatierten Ansicht: fett, kursiv, unterstrichen, Links, Überschriften, Listen, Zitate und Bilder im Text. Alles dazu unter [Formatiert schreiben](../markdown/).

## Anhänge

Klicke auf **Anhängen** oder ziehe Dateien aus dem Dateimanager ins Fenster (unter Wayland geht Ziehen nicht – nimm dort den Knopf). Im Modus **Formatiert** landen gezogene Bilder (PNG, JPEG, GIF, WebP) im Text statt in den Anhängen; über **Anhängen** gewählte Bilder bleiben Anhänge. Anhänge stehen mit Name und Größe in einer Leiste unter dem Text; das Kreuz entfernt einen. Dateinamen mit Umlauten kommen beim Empfänger unverändert an. Ist die Mail größer, als dein Server annimmt, warnt Franko dich vor dem Senden.

## Antworten und Weiterleiten

| Aktion | Kürzel | Was passiert |
| --- | --- | --- |
| **Antworten** | Strg+R | An den Absender (bzw. die Antwortadresse), Original als Zitat |
| **Allen antworten** | Strg+Shift+R | Zusätzlich an alle Empfänger außer dir selbst |
| **Weiterleiten** | Strg+L | Original im Text unter „Weitergeleitete Nachricht“, samt seinen Anhängen; mit dem Umschalter **Im Text / Als Anhang** oben im Fenster auch als Anhang – dann bleibt die Original-Mail unverändert |

Beim Antworten wählt Franko automatisch die Identität, an die die ursprüngliche Mail ging. Ob dein Text über oder unter dem Zitat steht, legst du pro Identität fest.

Im Modus **Formatiert** hängt das Zitat davon ab, wie die ursprüngliche Mail aussah:

- Auf eine **Text-Mail** antwortest du mit einem normalen Zitat, in dem du kürzen und zwischen den Zeilen antworten kannst.
- Bei einer **HTML-Mail** steht das Original als unveränderbarer Block im Zitat – mit Tabellen, Bildern und Gestaltung, so wie du es gelesen hast. Du kannst den Block als Ganzes löschen, aber nicht darin schreiben. Beim Senden geht er unverändert mit; nur Skripte und Stile, die Franko auch beim Lesen nicht ausführt, fallen weg.

Im Modus **Nur Text** wird jede Mail als Text zitiert.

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
