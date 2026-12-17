# CLAUDE.md – Franko

Franko ist ein schlanker, aber vollständiger **IMAP-Mailclient** für Windows, Linux und macOS, geschrieben in **Rust mit Iced**, Lizenz **MIT**. Dieses Repo ist ein Übergabepaket aus der Konzeptphase: Konzept, Design, Meilensteinplan und Anwenderhilfe liegen vor, der Code entsteht ab Meilenstein M00.

> **Erster Schritt:** Existiert der Ordner `_einrichten/`, zuerst `sh _einrichten/einrichten.sh` ausführen. Das legt `.claude/commands/` und `.github/` (CI, Pages, PR-Vorlage) an und entfernt den Ordner. Danach `git init` bzw. Remote `rellit/franko` einrichten.

## Wo was steht

| Thema | Datei | Verbindlichkeit |
| --- | --- | --- |
| Konzept (Funktionen, Architektur, Risiken, Entscheidungen) | `docs/konzept/KONZEPT.md` | Quelle der Wahrheit |
| Design (Screens, Tokens, Regeln) | `docs/design/DESIGN.md`, `docs/design/tokens.json`, `docs/design/screens/` | Verbindlich für die UI |
| Plan | `docs/plan/ROADMAP.md`, `docs/plan/meilensteine/M00…M15` | Reihenfolge und Abnahme |
| Teststrategie | `docs/plan/TESTSTRATEGIE.md` | Verbindlich |
| Architekturentscheidungen | `docs/adr/` | Jede neue Grundsatzentscheidung als ADR |
| Anwenderhilfe (GitHub Pages) | `site/src/content/docs/` (Deutsch), `…/docs/en/` (Englisch) | Muss zum Verhalten der App passen |
| Lizenz-Policy | `deny.toml`, `about.toml`, Abschnitt „Lizenzen“ im Konzept | Harte Regel |
| Release und Pakete | `docs/plan/RELEASE.md`, `packaging/`, `.github/workflows/release.yml`, ADR 0019 | Ablauf und Werkzeuge |

Bei Widersprüchen gilt: Entscheidungstabelle im Konzept > Konzepttext > Meilenstein-Datei > Mockup. Unklar oder nicht geregelt → nachfragen bzw. ADR-Entwurf mit Optionen vorlegen, nicht still entscheiden.

## Arbeitsweise

1. **Meilensteine in Reihenfolge** abarbeiten (`docs/plan/ROADMAP.md`). Der Slash-Befehl `/naechster-meilenstein` startet den nächsten offenen.
2. Pro Meilenstein ein Branch `m<NN>-<kurzname>`, kleine Commits, am Ende PR mit der Checkliste aus `.github/pull_request_template.md`.
3. **Erst Tests, dann Code** für alle reinen Logik-Teile (Rollen, Threads, MIME, Sync-Zustände). Abnahmekriterien der Meilenstein-Datei sind Testfälle.
4. Ein Meilenstein ist fertig, wenn alle Abnahmekriterien abgehakt sind, CI grün ist, die Anwenderhilfe den neuen Stand auf Deutsch und Englisch beschreibt und `docs/plan/ROADMAP.md` den Status zeigt.
5. Entscheidungen, die vom Konzept abweichen oder es ergänzen → `docs/adr/NNNN-titel.md` (Vorlage `docs/adr/0000-vorlage.md`) und Konzept nachziehen.
6. Nichts „nebenbei“ einbauen, was nicht im aktuellen Meilenstein steht. Auffälligkeiten als Notiz in die Meilenstein-Datei („Offene Punkte“).

## Harte Regeln

- **Lizenzen:** nur MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, 0BSD, Unicode-3.0, CDLA-Permissive-2.0 (und OFL-1.1 nur für Schriften). **Verboten:** GPL, LGPL, AGPL, SSPL, proprietär – also z. B. kein `sequoia-openpgp`, kein gebündeltes Hunspell/Enchant, keine mitgelieferten Rechtschreib-Wörterbücher. **MPL-2.0 nur nach Freigabe** (freigegeben für die Stylo-Familie in Blitz, ADR 0002; offen für `spellbook`). Ausnahme LGPL nur für die AppImage-Laufzeit (libfuse im Kopf der AppImage, ADR 0019), nie für Crates. `cargo deny check` muss grün sein; neue Abhängigkeiten im PR begründen.
- **UI liest nur aus dem Cache.** Kein Netzwerkzugriff aus dem UI-Thread; alles Netz läuft über die Sync-Engine bzw. klar abgegrenzte Dienste (Autodiscovery, Abruf externer Inhalte).
- **Geheimnisse** (Passwörter, Tokens, private Schlüssel) nur im Schlüsselbund des Systems oder passphrasegeschützt; nie im Klartext, nie im Log.
- **Entschlüsselte Inhalte** nie in Cache oder Volltextindex schreiben.
- **Externe Inhalte** (Bilder, CSS, Fonts) nur nach der Bilder-Regel laden, ohne Cookies und Referrer. HTML wird vor jeder Darstellung bereinigt, kein JavaScript.
- **Kein stilles TLS-Downgrade.** STARTTLS ist Pflicht, wenn gewählt; unverschlüsselt nur nach ausdrücklicher Warnung.
- **Server bleibt die Wahrheit.** Keine lokale Ablage, die andere Clients nicht sehen. Sonderordner-Attribute am Server nur per Opt-in setzen.
- **Keine Bestätigungsdialoge** für umkehrbare Aktionen – stattdessen Rückgängig.
- **Design-Tokens** statt Farbwerten im Code (`docs/design/tokens.json`).
- Unix/Windows/macOS gleichwertig: keine plattformspezifischen Pfade hart codieren (`directories`-Crate), CI auf allen drei.

## Oberflächensprache

- Deutsch ist die Quellsprache, Englisch kommt aus dem Katalog `crates/franko-core/i18n/en/*.txt` (ADR 0013). Jeder sichtbare Text läuft über `franko_core::i18n::tr`/`trf`; neue Texte bekommen im selben Commit ihren englischen Eintrag.
- `tests/english.rs` zeichnet jedes Fenster auf Englisch und schlägt bei fehlenden Einträgen und deutsch aussehenden Texten fehl. Neue Fenster und Seiten dort aufnehmen.
- `i18n::set` nie in Unit-Tests der Bibliothek (prozessweit); reine Helfer nehmen eine `Lang`.

## Technik

- Rust stable, Edition 2024, `rust-version` im Workspace festlegen.
- **Iced 0.14** (Version pinnen, Upgrades bewusst als eigener Schritt), Mehrfenster über `iced::daemon`.
- Async: `tokio`. IMAP: eigene Sitzungsschicht in `franko-imap`, Parser `imap-proto` (ADR 0003). MIME: `mail-parser`. SMTP und Mail bauen: `lettre`. TLS: `rustls` + `rustls-platform-verifier`. HTTP: `reqwest` (rustls). DNS: `hickory-resolver`. OAuth2: `oauth2`. Secrets: `keyring`. Cache: `rusqlite` (bundled, FTS5). HTML: `ammonia`, `html2text`, Darstellung mit Blitz (ADR 0002). Markdown: `pulldown-cmark`. OpenPGP: `pgp` (rPGP). S/MIME: `cms` (RustCrypto) mit eigener Prüf-/MIME-Schicht (ADR 0009); rPGP ohne Feature `bzip2`. Rechtschreibung: Windows-API über `windows`, macOS über `objc2-app-kit`, Linux über System-Hunspell-Wörterbücher (ADR 0008); nur `franko-spell` darf `unsafe` (FFI) mit `// SAFETY:`-Kommentar.
- Fehler: `thiserror` in Bibliotheks-Crates, `anyhow` nur in `franko-app`. Kein `unwrap()`/`expect()` außerhalb von Tests, außer mit Begründungskommentar.
- Logging: `tracing`; keine Mail-Inhalte, Adressen nur gekürzt, keine Secrets.

### Workspace-Aufbau (in M00 anlegen)

```
crates/
  franko-app        # Binary: Iced-UI, Fenster, Theme, Einstellungen
  franko-core       # Domänenmodell ohne I/O: Konten, Rollen, Aktionen, Threads, Undo
  franko-store      # SQLite-Cache, Migrationen, FTS5, Blob-Ablage
  franko-imap       # Sync-Engine je Konto, Verbindungen, IDLE/NOTIFY, Offline-Queue
  franko-smtp       # Versand, Postausgang (eigener SMTP-Client, ADR 0010)
  franko-net        # TCP, TLS (rustls), Zertifikats-Pinning, gemeinsam für IMAP und SMTP
  franko-mime       # Parsen, Bauen, Sanitizing, Markdown → multipart/alternative, Zitate
  franko-html       # Trait für die HTML-Engine + Adapter
  franko-crypto     # OpenPGP, S/MIME, Schlüsselverwaltung
  franko-secrets    # Schlüsselbund-Abstraktion
  franko-spell      # Rechtschreibung je Plattform
  franko-discovery  # Autoconfig, ISPDB, DNS-SRV, OAuth2-Flows
xtask/              # Hilfsaufgaben (Lizenzliste erzeugen, Fixtures)
tests/              # Integrationstests, Fixtures (Mails, Schlüssel)
site/               # GitHub-Pages-Site mit Anwenderhilfe (Astro Starlight)
```

`franko-core` hat keine Abhängigkeit auf Iced, Tokio oder Netz – dort liegt die testbare Logik.

## Befehle

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                      # Unit- und Headless-UI-Tests
cargo test --workspace -- --ignored         # Integrationstests (Docker-Testumgebung, siehe TESTSTRATEGIE)
cargo deny check                            # Lizenzen, Advisories, Quellen
cargo xtask licenses                        # deny (Lizenzen) + cargo about → target/licenses.html
cargo xtask icons                           # Programmsymbole packaging/icons/ aus docs/design/logo.svg
cargo run -p franko-app                     # Binary heißt `franko`

cd site && npm ci && npm run dev            # Anwenderhilfe lokal
```

Umgebung: `FRANKO_PROFILE_DIR=<ordner>` legt Einstellungen/Daten/Cache unter einen Ordner (Tests, Screenshots);
`FRANKO_LOG=debug` für mehr Protokoll; `FRANKO_STARTUP_PROBE=1` misst die Startzeit bis zum ersten Bild und beendet;
`ICED_TEST_BACKEND=tiny-skia` lässt die Headless-UI-Tests ohne GPU laufen (so in CI);
`FRANKO_SNAPSHOT_DIR=<ordner>` schreibt beim Layout-Test Bilder des Hauptfensters zum Ansehen.

Plattformpfade kommen aus `etcetera` statt `directories` (MPL-2.0 über `option-ext`, siehe ADR 0004).

## Anwenderhilfe

- Liegt in `site/src/content/docs/` (Deutsch, Starlight, unter `/`) und `site/src/content/docs/en/` (Englisch, unter `/en/`). Jede für Nutzer sichtbare Änderung aktualisiert die passende Seite im selben PR.
- Seiten beschreiben **Verhalten**, nicht Code. Menü- und Knopfnamen exakt wie in der App.
- **Englisch mitpflegen:** Deutsch ist die Quelle. Jede neue oder geänderte deutsche Seite bekommt im selben Commit die englische Fassung unter `en/` mit gleichem Pfad und Dateinamen. Die App spricht Deutsch und Englisch (ADR 0013): UI-Namen stehen in der englischen Hilfe **englisch und fett**, genau wie im englischen Katalog `crates/franko-core/i18n/en/*.txt` (`**Settings → Accounts**`). Tasten international (Ctrl statt Strg). Bilder und Imports unter `en/` brauchen ein `../` mehr. Neue Sidebar-Gruppen in `astro.config.mjs` bekommen `translations: { en: … }`. `npm run build` bricht ab, wenn eine Seite nur in einer Sprache existiert (`scripts/check-i18n.mjs`) oder ein interner Link oder Anker ins Leere zeigt (`scripts/check-links.mjs`), und meldet einen Hinweis, wenn eine deutsche Seite neuer ist als ihre Übersetzung. Besucher ohne deutschen Browser leitet `src/lang-redirect.js` auf `/en/` um; die Wahl im Sprachumschalter hat Vorrang.
- Screenshots: bis zur echten App die Mockups aus `docs/design/screens/`, danach echte Screenshots in `site/src/assets/screens/` ersetzen.
- Die Hilfe enthält derzeit den **geplanten** V1-Stand. Abschnitte, die noch nicht implementiert sind, bleiben stehen, bis der Meilenstein sie umsetzt; der Hinweis „in Entwicklung“ auf der Startseite fällt mit M15.
- Wo das Konzept schweigt, hat die Hilfe UI-Namen, Kürzel und Pfade festgelegt. Diese stehen in `docs/plan/HILFE-ANNAHMEN.md`: entweder so umsetzen oder Hilfe und Liste im selben PR anpassen.
- Interne Links immer **relativ** (`../../referenz/tastenkuerzel/`), nie mit `/franko/` am Anfang, damit `base` änderbar bleibt. Vor dem Merge: `npm run build` in `site/` muss durchlaufen.
- **Sitemap mitpflegen:** Starlight erzeugt `sitemap-index.xml` aus allen Seiten, `site/src/pages/robots.txt.ts` verweist aus `site` heraus darauf. Nie eine Sitemap oder robots.txt von Hand anlegen. `npm run build` ruft `site/scripts/check-sitemap.mjs` auf und bricht ab, wenn eine Seite fehlt, die Sitemap ins Leere zeigt oder eine fremde Domain enthält. Seiten außerhalb von `src/content/docs/` (z. B. `src/pages/*.astro`) landen ebenfalls in der Sitemap; soll eine Seite nicht in Suchmaschinen, bekommt sie `noindex` und fehlt dann zu Recht. Bei Domainwechsel nur `site` ändern und Tim darauf hinweisen, dass er die neue Sitemap in der Google Search Console einreicht.
- **Impressum, Datenschutz, Kontakt** stammen von strax-edit.dev: Texte in `site/src/components/legal/` (auf beiden Sprachfassungen deutsch), Formular in `site/src/components/ContactForm.astro`, Links in der Fußzeile (`site/src/components/Footer.astro`). Das Formular schickt an das Kontakt-Relay aus dem Strax-Repo (`site/contact-relay`, läuft auf rellit.de), das `https://franko-mail.org` als `[[site]]` kennen muss. Ändert sich, womit die Seite oder die App Verbindungen aufbaut oder was sie im Browser speichert, die Datenschutzerklärung (Ziffern 2 und 8) im selben PR nachziehen.

## Annahmen, die zu prüfen sind

- GitHub-Repo `rellit/franko`, Pages mit eigener Domain unter `https://franko-mail.org/` (`site` in `site/astro.config.mjs`, kein `base`; die Domain steht in Settings → Pages, eine `public/CNAME` wird beim Deploy per Actions ignoriert). `https://rellit.github.io/franko/` leitet dorthin um.
- macOS-Builds vorerst unsigniert (Entscheidung), Signatur später.

## Offene Entscheidungen (nicht still entscheiden)

MPL-2.0 für `spellbook` (ADR 0008)? · Lizenz `bzip2-1.0.6` (ADR 0009)? · OAuth2-Client-IDs für Google/Microsoft · eigene Domain · Lokale Filterregeln/Sieve nach V1 · OpenPGP-Smartcards/GnuPG nach V1 · Markenrecherche „Franko“ vor erster öffentlicher Version.
