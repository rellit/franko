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

Die Sprache steht unten im Verfassen-Fenster und lässt sich pro Mail umschalten; **Nicht prüfen** schaltet die Prüfung für diese Mail aus. Die Vorgabe legst du pro [Identität](../identitaeten-und-signaturen/) fest, **Wie das System** nimmt die Sprache deines Systems. Zur Auswahl stehen nur Sprachen, für die auf deinem System ein Wörterbuch installiert ist. Gibt es gar keins, steht unten „Kein Wörterbuch installiert – Prüfung aus“; **Einrichten** daneben öffnet **Einstellungen → Schreiben**, wo steht, was zu installieren ist (siehe unten). Sobald Wörterbücher da sind, erscheint die Sprachauswahl – auch in schon offenen Fenstern.

Dein Benutzerwörterbuch findest du unter **Einstellungen → Schreiben → Benutzerwörterbuch**: Dort fügst du Wörter hinzu und entfernst sie wieder; **Rückgängig** holt ein entferntes Wort zurück. Es gilt auf jedem System gleich und liegt als `woerterbuch.txt` in Frankos Datenordner.

## Wörterbücher installieren

**Windows.** Die Rechtschreibprüfung gehört zu den Sprachpaketen. Öffne **Einstellungen → Zeit und Sprache → Sprache und Region**, füge die Sprache hinzu bzw. öffne ihre **Sprachoptionen** und installiere die Funktion **Standardtastatur/Rechtschreibung**, falls sie fehlt.

**macOS.** Die Rechtschreibprüfung ist für viele Sprachen eingebaut. Unter **Systemeinstellungen → Tastatur → Texteingabe → Bearbeiten** wählst du bei **Rechtschreibung** die Sprachen bzw. **Automatisch nach Sprache**.

**Linux.** Franko nutzt die Bibliothek `libhunspell` und Hunspell-Wörterbücher; beides kommt aus den Paketen deiner Distribution. Fehlt etwas, zeigt **Einstellungen → Schreiben → Rechtschreibprüfung** unter Arch, Debian, Ubuntu, Fedora und ihren Ablegern (etwa Manjaro, Linux Mint, AlmaLinux) den passenden Befehl für Deutsch und Englisch. **Befehl kopieren** legt ihn in die Zwischenablage; führe ihn im Terminal aus und klicke danach **Erneut suchen** – ein Neustart ist nicht nötig.

Von Hand installierst du die Pakete so:

| Distribution | Befehl |
| --- | --- |
| Arch, Manjaro | `sudo pacman -S --needed hunspell hunspell-de hunspell-en_us` |
| Debian, Ubuntu, Linux Mint | `sudo apt install libhunspell-1.7-0 hunspell-de-de hunspell-en-us` |
| Fedora | `sudo dnf install hunspell hunspell-de hunspell-en-US` |
| openSUSE | `sudo zypper install hunspell myspell-de_DE myspell-en_US` |

Für andere Sprachen gibt es Pakete nach demselben Muster, etwa `hunspell-fr` (Arch, Fedora) oder `hunspell-fr` bzw. `hunspell-es` (Debian, Ubuntu). Franko sucht die Wörterbücher in den üblichen Ordnern (`/usr/share/hunspell`, `/usr/share/myspell`, `~/.local/share/hunspell`).
