# M11 – Identitäten, Signaturen & Rechtschreibung

**Ziel:** Mehrere Absender pro Konto mit eigenen Signaturen; Rechtschreibprüfung über Systemwörterbücher auf allen drei Plattformen.

**Voraussetzungen:** M10, ADR Rechtschreib-APIs · **Konzept:** Verfassen, Identitäten und Signaturen (Rechtschreibprüfung)

## Umfang

- Identitäten pro Konto: Name, Adresse, Antwort-an, Standard-Signatur für neue Mails und für Antworten/Weiterleitungen (jeweils auch „keine“), Zitat-Position, Standard-Editormodus; Identitätswahl beim Antworten nach An, Cc, Delivered-To.
- Signaturen als zentrale, benannte Liste (Nur Text oder Formatiert, gleicher Editor wie beim Verfassen); Auswahl im Verfassen-Fenster; Wechsel der Identität tauscht die Signatur, solange sie nicht von Hand geändert wurde; Position über/unter dem Zitat; Trennzeile `-- ` optional. Bilder in Signaturen folgen nach V1.
- `franko-spell`: Trait `SpellChecker` mit Backends Windows (`ISpellChecker`), macOS (`NSSpellChecker`), Linux (Hunspell-Wörterbücher des Systems laut ADR); ohne Wörterbuch: Prüfung aus, Hinweis in den Einstellungen.
- Sprache pro Mail wählbar, Standard pro Identität; automatische Erkennung optional (falls Plattform-API das bietet).
- Markierung im Editor (farbig, keine Wellenlinien – ADR 0007), Linux-Anbindung nach ADR 0008, Vorschläge im Kontextmenü, „Zum Wörterbuch hinzufügen“ (eigene Liste, plattformneutral).
- Zitate, Signatur, Adressen, URLs und Code-Blöcke werden nicht geprüft.

## Abnahmekriterien

- [ ] Identitätswechsel im Verfassen-Fenster tauscht Absender und Signatur, nicht aber den bisherigen Text; eine von Hand geänderte Signatur bleibt stehen (UI-Test).
- [ ] Antwort an eine Mail, die an einen Alias ging, wählt diese Identität (Unit).
- [ ] Rechtschreibprüfung erkennt „Feher“ als Fehler und schlägt „Fehler“ vor – auf jeder Plattform mit installiertem deutschem Wörterbuch (plattformspezifische Tests, die ohne Wörterbuch übersprungen werden).
- [ ] Ohne Wörterbuch kein Fehler und kein Absturz, sondern Hinweis (Test).
- [ ] Zitate und URLs bleiben unmarkiert (Unit).
- [ ] Eigenes Wörterbuch bleibt nach Neustart erhalten.

## Tests

Unit (Bereiche ausklammern, Identitätswahl), plattformspezifische Tests in der CI-Matrix.

## Anwenderhilfe

`schreiben/identitaeten-und-signaturen.md`, `schreiben/rechtschreibung.md` (inkl. „Wörterbücher installieren“ je Plattform).

## Offene Punkte
