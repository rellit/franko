## Meilenstein

<!-- z. B. M04 – Lesen: Ordnerbaum, Liste, Vorschau -->

## Was ändert sich

## Checkliste

- [ ] Abnahmekriterien des Meilensteins, die dieser PR betrifft, sind als Tests umgesetzt und grün
- [ ] `cargo fmt`, `cargo clippy -D warnings`, `cargo test` grün auf allen drei Plattformen
- [ ] `cargo deny check` grün; neue Abhängigkeiten unten mit Lizenz begründet
- [ ] Anwenderhilfe (`site/src/content/docs/`) beschreibt das neue Verhalten
- [ ] Konzept/ADR angepasst, falls etwas vom Konzept abweicht
- [ ] Keine Secrets, Mail-Inhalte oder Klartext entschlüsselter Mails in Logs, Cache oder Tests

## Neue Abhängigkeiten

| Crate | Lizenz | Wofür |
| --- | --- | --- |
