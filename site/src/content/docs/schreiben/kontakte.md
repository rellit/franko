---
title: Kontakte
description: Namen und Adressen merken, beim Schreiben vorschlagen lassen, importieren und exportieren – und die Adressbücher des Systems.
sidebar:
  order: 6
---

Franko ist keine Kontaktverwaltung, merkt sich aber auf Wunsch Namen und Adressen. Ein Kontakt hat einen **Namen**, eine oder mehrere **Adressen**, eine **Notiz** und seine **OpenPGP-Schlüssel** – mehr nicht.

![Einstellungsseite Kontakte mit Suche, drei Kontakten und den Adressbüchern des Systems](../../../assets/screens/franko-kontakte-hell.png)

## Kontakte anlegen

- **Aus einer Mail:** Im Mailkopf öffnet **…** ein Menü; **Absender zu Kontakten hinzufügen** übernimmt den Absender mit Namen. Steht er schon in den Kontakten, fehlt der Eintrag. Gibt es die Adresse schon, ändert sich nichts – außer der Kontakt hatte noch keinen Namen.
- **Von Hand:** Unter **Einstellungen → Kontakte** legst du mit **Kontakt hinzufügen** einen neuen an. Dort änderst du auch Namen, Adressen und Notiz oder entfernst einen Kontakt (mit **Rückgängig**).

## OpenPGP-Schlüssel

Im Kontakt zeigt der Abschnitt **OPENPGP-SCHLÜSSEL** die Schlüssel zu seinen Adressen: Fingerabdruck, Adressen, Herkunft und Stand – **Überprüft**, **Angenommen**, **Angeboten** oder **Nicht in der Schlüsselablage** (der Kontakt nennt einen Schlüssel, den Franko noch nicht hat).

- **Suchen** fragt die gewählten [Schlüsselverzeichnisse](../../sicherheit/schluessel-verwalten/#schlüsselverzeichnisse) nach den Adressen des Kontakts und nach fehlenden Schlüsseln.
- **Importieren …** liest eine Schlüsseldatei für diesen Kontakt.
- **Entfernen** löst den Schlüssel vom Kontakt und von seinen Adressen; gleich danach holt **Rückgängig** ihn zurück. Der Schlüssel selbst bleibt unter **Schlüssel & Zertifikate**.
- **Als überprüft markieren** und **Schlüssel übernehmen** wirken wie unter [Schlüssel verwalten](../../sicherheit/schluessel-verwalten/#vertrauen).

Mit **Automatisch suchen** sucht Franko für neue und importierte Kontakte von selbst. Übernimmst du einen Schlüssel aus einer Mail, erscheint er beim passenden Kontakt.

## Beim Schreiben

Tippst du in **An**, **Cc** oder **Bcc** einen Namen oder einen Teil einer Adresse, schlägt Franko zuerst passende Kontakte vor, danach Adressen aus deinen bisherigen Mails. Ein Kontakt mit mehreren Adressen erscheint mit jeder Adresse einzeln. Das gilt genauso beim Antworten und Weiterleiten.

## Importieren und exportieren

Deine Kontakte liegen als **vCard-Datei** `contacts.vcf` in Frankos Datenordner – ein Format, das fast jedes Adressbuch lesen kann.

- **Importieren …** liest eine `.vcf`-Datei (vCard 2.1, 3.0 oder 4.0, etwa aus Thunderbird, Outlook, Google Kontakte oder vom Telefon). Franko übernimmt Name, Adressen, Notiz und eingebettete OpenPGP-Schlüssel (wie ein Import von Hand); Telefonnummern, Fotos und Ähnliches lässt es weg. Kontakte mit einer Adresse, die es schon gibt, werden ergänzt statt verdoppelt. Einträge ohne Adresse überspringt Franko und sagt, wie viele es waren.
- **Exportieren …** schreibt alle Kontakte in eine `.vcf`-Datei, Schlüssel nur als Fingerabdruck (`KEY:openpgp4fpr:…`).
- **Mit Schlüsseln exportieren …** bettet die öffentlichen Schlüssel ein – so bringst du Kontakte samt Schlüsseln auf ein anderes Gerät.

In `contacts.vcf` selbst stehen Schlüssel nur als Fingerabdruck; die Schlüssel liegen in der Schlüsselablage.

## Adressbücher des Systems

Ist **Adressbücher des Systems einbeziehen** eingeschaltet (Standard), schlägt Franko beim Schreiben auch Adressen aus dem Adressbuch deines Systems vor. Franko liest diese Adressbücher nur, ändert nichts daran und übernimmt sie nicht in seine eigenen Kontakte.

| System | Was Franko liest |
| --- | --- |
| Linux mit GNOME | die Adressbücher von GNOME Kontakte bzw. Evolution, auch eingebundene Online-Konten |
| Linux mit KDE | das persönliche Adressbuch (vCard-Ordner) |
| Linux, Franko als Flatpak | nichts: Die Sandbox gibt die Adressbücher nicht frei |
| macOS | noch nicht – folgt mit dem signierten App-Paket |
| Windows | nicht möglich: Windows gibt sein Adressbuch nur an Apps aus dem Store heraus |

Unter der Einstellung steht, welche Adressbücher Franko gefunden hat und wie viele Adressen darin stehen.
