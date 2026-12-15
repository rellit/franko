---
description: Abnahmekriterien eines Franko-Meilensteins prüfen
---

Prüfe den Meilenstein $ARGUMENTS (z. B. „M04“) gegen seine Abnahmekriterien in `docs/plan/meilensteine/`.

- Führe `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` und – falls der Meilenstein Integrationstests hat – die Integrationstests aus.
- Gehe jedes Abnahmekriterium einzeln durch: Welcher Test deckt es ab? Ist er grün? Fehlt einer, schreibe ihn oder melde die Lücke.
- Prüfe, ob die Anwenderhilfe zum Verhalten passt (Menü- und Knopfnamen, Tastenkürzel), ob `docs/plan/HILFE-ANNAHMEN.md` stimmt und ob `npm run build` in `site/` durchläuft.
- Prüfe `cargo deny check`.
- Ergebnis als Tabelle: Kriterium · Test · Status. Erst wenn alles grün ist, den Status in `docs/plan/ROADMAP.md` auf „fertig“ setzen.
