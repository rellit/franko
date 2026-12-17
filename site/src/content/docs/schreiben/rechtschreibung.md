---
title: Rechtschreibprüfung
description: Wie Franko die Rechtschreibprüfung deines Systems nutzt und wie du Wörterbücher installierst.
sidebar:
  order: 4
---

Franko prüft deine Rechtschreibung während du schreibst und markiert unbekannte Wörter. Es bringt dafür keine eigenen Wörterbücher mit, sondern nutzt die deines Betriebssystems – so stimmt die Prüfung mit deinen anderen Programmen überein.

## Benutzen

- **Rechtsklick** auf ein markiertes Wort zeigt Vorschläge. Ein Klick ersetzt das Wort.
- **Ignorieren** blendet die Markierung in dieser Mail aus.
- **Zum Wörterbuch hinzufügen** merkt sich das Wort dauerhaft in Frankos eigenem Benutzerwörterbuch.

Nicht geprüft werden Zitate, deine Signatur, E-Mail- und Webadressen sowie Code.

## Sprache wählen

Die Sprache steht unten im Verfassen-Fenster und lässt sich pro Mail umschalten; **Nicht prüfen** schaltet die Prüfung für diese Mail aus. Die Vorgabe legst du pro [Identität](../identitaeten-und-signaturen/) fest, **Wie das System** nimmt die Sprache deines Systems. Zur Auswahl stehen nur Sprachen, für die auf deinem System ein Wörterbuch installiert ist. Gibt es gar keins, steht unten „Kein Wörterbuch installiert – Prüfung aus“.

Dein Benutzerwörterbuch findest du unter **Einstellungen → Schreiben → Benutzerwörterbuch**: Dort fügst du Wörter hinzu und entfernst sie wieder; **Rückgängig** holt ein entferntes Wort zurück. Es gilt auf jedem System gleich und liegt als `woerterbuch.txt` in Frankos Datenordner.

## Wörterbücher installieren

**Windows.** Die Rechtschreibprüfung gehört zu den Sprachpaketen. Öffne **Einstellungen → Zeit und Sprache → Sprache und Region**, füge die Sprache hinzu bzw. öffne ihre **Sprachoptionen** und installiere die Funktion **Standardtastatur/Rechtschreibung**, falls sie fehlt.

**macOS.** Die Rechtschreibprüfung ist für viele Sprachen eingebaut. Unter **Systemeinstellungen → Tastatur → Texteingabe → Bearbeiten** wählst du bei **Rechtschreibung** die Sprachen bzw. **Automatisch nach Sprache**.

**Linux.** Franko nutzt Hunspell-Wörterbücher. Installiere das Paket deiner Sprache, zum Beispiel:

| Distribution | Deutsch | Englisch |
| --- | --- | --- |
| Arch | `hunspell-de` | `hunspell-en_us` |
| Debian, Ubuntu | `hunspell-de-de` | `hunspell-en-us` |
| Fedora | `hunspell-de` | `hunspell-en-US` |

Starte Franko danach neu. Franko sucht die Wörterbücher in den üblichen Ordnern (z. B. `/usr/share/hunspell`).
