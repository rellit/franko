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

- [x] Identitätswechsel im Verfassen-Fenster tauscht Absender und Signatur, nicht aber den bisherigen Text; eine von Hand geänderte Signatur bleibt stehen (UI-Test). → `tests/personal.rs::signature_follows_the_identity_until_edited_by_hand`, `reply_gets_the_reply_signature_above_the_quote_and_a_later_pick_too`
- [x] Antwort an eine Mail, die an einen Alias ging, wählt diese Identität (Unit). → `franko-mime` `compose::tests` (`pick_identity` nach An, Cc, Delivered-To)
- [x] Rechtschreibprüfung erkennt „Feher“ als Fehler und schlägt „Fehler“ vor – auf jeder Plattform mit installiertem deutschem Wörterbuch (plattformspezifische Tests, die ohne Wörterbuch übersprungen werden). → `hunspell::tests::finds_feher_and_suggests_fehler` (Linux, mit echter `libhunspell`), `win::tests::…`, `mac::tests::…` (CI-Matrix; lokal nur per Cross-Clippy geprüft)
- [x] Ohne Wörterbuch kein Fehler und kein Absturz, sondern Hinweis (Test). → `franko-spell` `without_dictionary_nothing_is_wrong`, `tests/personal.rs::without_a_dictionary_nothing_is_marked_and_a_hint_says_why`
- [x] Zitate und URLs bleiben unmarkiert (Unit). → `scan::tests`, `quotes_and_urls_stay_unmarked`
- [x] Eigenes Wörterbuch bleibt nach Neustart erhalten. → `user_dict::tests::survives_a_restart`; Bearbeiten unter Einstellungen → Schreiben (`tests/personal.rs::user_dictionary_on_the_writing_page`)

## Tests

Unit (Bereiche ausklammern, Identitätswahl), plattformspezifische Tests in der CI-Matrix.

## Anwenderhilfe

`schreiben/identitaeten-und-signaturen.md`, `schreiben/rechtschreibung.md` (inkl. „Wörterbücher installieren“ je Plattform).

## Offene Punkte

- Automatische Spracherkennung ist nicht eingebaut (optional laut Umfang): Hunspell kann es nicht, und eine
  Erkennung nur unter macOS/Windows wäre ungleich. Die Sprache kommt aus der Identität, sonst vom System.
- Statt „nicht verfügbar“ in der Sprachauswahl zeigt Franko nur installierte Sprachen und ohne Wörterbuch einen
  Hinweis (Hilfe und HILFE-ANNAHMEN angepasst).
- Linux nutzt die System-`libhunspell` (ADR 0008, Weg L2); die MPL-Freigabe für `spellbook` bleibt offen.
- Windows- und macOS-Backend sind lokal nur per Cross-Clippy geprüft; der echte Lauf passiert in der CI-Matrix.
