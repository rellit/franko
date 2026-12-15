---
title: Identitäten und Signaturen
description: Mehrere Absenderadressen pro Konto und passende Signaturen.
sidebar:
  order: 3
---

## Identitäten

Eine **Identität** ist eine Absenderadresse mit Namen. Jedes Konto hat mindestens eine. Wenn du über ein Konto mit mehreren Adressen schreibst – etwa `info@` und `vorname@` –, lege für jede eine Identität an: **Einstellungen → Konten →** Konto wählen **→ Identitäten → Identität hinzufügen**.

| Feld | Bedeutung |
| --- | --- |
| **Name** | So erscheinst du beim Empfänger |
| **Adresse** | Die Absenderadresse |
| **Antwort an** | Optional: Adresse, an die Antworten gehen sollen |
| **Signatur für neue Mails** | Eine Signatur aus deiner Liste oder „keine“ |
| **Signatur für Antworten und Weiterleitungen** | Ebenso; oft eine kürzere |
| **Antwort über / unter dem Zitat** | Wo dein Text beim Antworten steht |
| **Editor-Modus** | Startet neue Mails in **Nur Text** oder **Formatiert** |
| **Rechtschreibung** | Vorgabesprache der Rechtschreibprüfung |
| **Signieren / Verschlüsseln** | Verfahren (S/MIME oder OpenPGP) und ob standardmäßig signiert wird |

Beim Antworten wählt Franko automatisch die Identität, an die die Mail gerichtet war.

:::caution
Viele Server lassen nur Absenderadressen zu, die zu deinem Konto gehören. Trägst du eine fremde Adresse ein, kann der Versand fehlschlagen oder die Mail beim Empfänger im Spam landen.
:::

## Signaturen

Signaturen pflegst du zentral unter **Einstellungen → Signaturen** als Liste mit Namen, etwa „Firma lang“, „Firma kurz“, „Privat“. Jede Signatur kann **Nur Text** oder **Formatiert** sein; der Editor ist derselbe wie beim Schreiben.

In den Identitäten legst du fest, welche Signatur bei neuen Mails und welche bei Antworten eingefügt wird.

Im Verfassen-Fenster kannst du die Signatur jederzeit über die Auswahl unten wechseln. Wechselst du die Absender-Identität, tauscht Franko die Signatur automatisch mit aus – es sei denn, du hast sie von Hand geändert.

**Trennzeile:** Auf Wunsch stellt Franko die übliche Trennzeile `-- ` vor die Signatur. Viele Mailprogramme erkennen daran die Signatur und blenden sie beim Antworten aus. Einstellbar unter **Einstellungen → Signaturen**.

:::note
Bilder in Signaturen (z. B. ein Logo) sind für eine spätere Version geplant.
:::
