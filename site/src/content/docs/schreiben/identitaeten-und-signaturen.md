---
title: Identitäten und Signaturen
description: Mehrere Absenderadressen pro Konto und passende Signaturen.
sidebar:
  order: 3
---

## Identitäten

Eine **Identität** ist eine Absenderadresse mit Namen. Jedes Konto hat mindestens eine. Wenn du über ein Konto mit mehreren Adressen schreibst – etwa `info@` und `vorname@` –, lege für jede eine Identität an: In den **Einstellungen** links unter **KONTEN** beim Konto auf **Konto**, dann im Abschnitt **Identitäten** auf **Identität hinzufügen**. Name und Signaturen übernimmt die neue Identität von der ersten. **Entfernen** löscht eine Identität ohne Rückfrage; **Rückgängig** holt sie zurück.

| Feld | Bedeutung |
| --- | --- |
| **Name** | So erscheinst du beim Empfänger |
| **Adresse** | Die Absenderadresse |
| **Antwort an** | Optional: Adresse, an die Antworten gehen sollen |
| **Signatur für neue Mails** | Eine Signatur aus deiner Liste oder **Keine** |
| **Signatur für Antworten und Weiterleitungen** | Ebenso; oft eine kürzere |
| **Antwort über / unter dem Zitat** | Wo dein Text beim Antworten steht |
| **Editor-Modus** | Startet neue Mails in **Nur Text** oder **Formatiert** |
| **Rechtschreibung** | Vorgabesprache der Rechtschreibprüfung; **Wie das System** nimmt die Sprache des Systems |
| **Verschlüsselung** | Verfahren (**OpenPGP** oder **S/MIME**) und **Neue Mails standardmäßig signieren** |
| **Meinen Schlüssel mitschicken (Autocrypt)** | Legt deinen öffentlichen OpenPGP-Schlüssel jeder Mail unsichtbar in den Mailkopf, damit andere dir verschlüsselt schreiben können (Vorgabe: an) |
| **Verschlüsselung bevorzugen** | Teilt anderen per Autocrypt mit, dass du verschlüsselte Mails möchtest. Wünschen das alle Empfänger ebenso, schaltet Franko **Verschlüsseln** selbst ein |
| **Verschlüsseln, wenn möglich** | Schaltet **Verschlüsseln** ein, sobald für alle Empfänger Schlüssel vorliegen |
| **Öffentlichen Schlüssel anhängen** | Hängt deinen öffentlichen Schlüssel zusätzlich als Datei `OpenPGP_0x….asc` an, für Empfänger, deren Programm Autocrypt nicht kennt |

Die vier OpenPGP-Schalter wirken, sobald es für die Adresse der Identität einen eigenen OpenPGP-Schlüssel gibt – auch wenn die Identität mit S/MIME signiert. Wie Franko mit Schlüsseln umgeht, die andere mitschicken, steht unter [Schlüssel verwalten](../../sicherheit/schluessel-verwalten/#mitgeschickte-schlüssel).

Beim Antworten wählt Franko automatisch die Identität, an die die Mail gerichtet war.

:::caution
Viele Server lassen nur Absenderadressen zu, die zu deinem Konto gehören. Trägst du eine fremde Adresse ein, kann der Versand fehlschlagen oder die Mail beim Empfänger im Spam landen.
:::

## Signaturen

Signaturen pflegst du zentral unter **Einstellungen → Signaturen** als Liste mit Namen, etwa „Firma lang“, „Firma kurz“, „Privat“. Jede Signatur kann **Nur Text** oder **Formatiert** sein.

Eine **formatierte** Signatur bearbeitest du im selben Editor wie eine Mail: mit fett, kursiv, unterstrichen, Links und Bildern, etwa einem Firmenlogo. Über der Signatur steht dafür eine kleine Formatleiste mit **Bild einfügen**; die Größe eines Bilds stellst du wie in der Mail am Griff oder mit **Klein**, **Mittel**, **Groß** und **Original** ein. Bilder aus der Zwischenablage gehen auch. Franko legt die Bilder im Ordner `signatures` neben der Einstellungsdatei ab.

![Einstellungsseite Signaturen mit geöffneter Signatur „Privat“ und der Trennzeile](../../../assets/screens/franko-signaturen-hell.png)

In den Identitäten legst du fest, welche Signatur bei neuen Mails und welche bei Antworten eingefügt wird.

Im Verfassen-Fenster kannst du die Signatur jederzeit über die Auswahl unten wechseln. Wechselst du die Absender-Identität, tauscht Franko die Signatur automatisch mit aus – es sei denn, du hast sie von Hand geändert oder unten von Hand eine andere gewählt. Bei Antworten steht die Signatur über dem Zitat, wenn du über dem Zitat antwortest, sonst unter dem Zitat.

In Mails im Modus **Formatiert** erscheint die Signatur mit Formatierung und Bildern; die Bilder gehen eingebettet mit, nicht als Anhang. In Mails im Modus **Nur Text** steht ihre Textfassung – ohne Bilder.

**Trennzeile:** Auf Wunsch stellt Franko die übliche Trennzeile `-- ` vor die Signatur. Viele Mailprogramme erkennen daran die Signatur und blenden sie beim Antworten aus. Einstellbar unter **Einstellungen → Signaturen**.

:::note
Wechselst du eine formatierte Signatur auf **Nur Text**, bleibt nur ihr Text; Formatierung und Bilder fallen weg.
:::
