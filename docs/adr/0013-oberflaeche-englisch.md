# 0013 – Oberfläche auf Deutsch und Englisch

- **Status:** angenommen
- **Datum:** 2026-12-16
- **Meilenstein:** nach M10 (Wunsch des Maintainers)

## Kontext

Konzept und Hilfe gingen davon aus, dass Franko in V1 nur Deutsch spricht; die englische Hilfe nannte deshalb
deutsche Knopfnamen mit englischer Bedeutung. Der Maintainer möchte Englisch als zweite Sprache der Oberfläche,
auf nicht deutschen Systemen als Vorgabe, und die Sprache in den Einstellungen wählbar.

## Optionen

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| Fluent (`fluent-bundle`) mit IDs | Plural- und Grammatikregeln, Standard bei Mozilla | neue Abhängigkeiten, jeder Text braucht eine ID, Tests müssten IDs auflösen | Apache-2.0/MIT |
| gettext-artig: deutscher Text ist der Schlüssel, eigener kleiner Katalog | keine neue Abhängigkeit, Code bleibt lesbar, deutsche Tests unverändert | keine automatische Pluralbildung (zwei Schlüssel), Katalog muss gepflegt werden | – |

## Entscheidung

Deutsch bleibt Quellsprache. `franko_core::i18n` übersetzt an der Stelle der Anzeige (`tr`, `trf` mit benannten
Platzhaltern) aus einem englischen Katalog (`crates/franko-core/i18n/en/*.txt`, eine Datei je Bereich). Die Einstellung
**Darstellung → Sprache** bietet *Wie das System*, *Deutsch* und *English*; „Wie das System“ heißt Deutsch, wenn die
Systemsprache mit `de` beginnt, sonst Englisch. Die Systemsprache liefert `sys-locale` (steckt über `cosmic-text`
ohnehin schon im Baum), `FRANKO_LANG` überschreibt sie (Screenshots). Die Sprache wirkt sofort.

## Folgen

- Prüfungen: Unit-Tests des Katalogs (Format, Platzhalter, keine widersprüchlichen Doppel), `tests/english.rs`
  zeichnet jedes Fenster auf Englisch und meldet fehlende Einträge (`i18n::missing`) und deutsch aussehende Texte.
- Zahlen und Datumsangaben folgen der Sprache („1.500“/„1,500“, „Gestern“/„Yesterday“).
- Texte, die Franko in ausgehende Mails schreibt (Zitatkopf, Weiterleitung), folgen der Oberflächensprache.
- Hilfe: Die englische Hilfe nennt jetzt die englischen Namen der Oberfläche; die Regel in `CLAUDE.md` ist angepasst.
- Konzept: Abschnitt „Sprache“ ergänzt. Weitere Sprachen brauchen nur einen weiteren Katalog und einen Eintrag in `Lang`.
