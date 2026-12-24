# M15 – Release 1.0

**Ziel:** Franko 1.0 ist für Windows, Linux und macOS installierbar, erreicht die Zielwerte und ist vollständig dokumentiert.

**Voraussetzungen:** alle anderen Meilensteine, auch M16 (WYSIWYG-Editor, nach 0.9 dazugekommen) · **Konzept:** Phasen, Lizenzen

## Umfang

- Release-Workflow (GitHub Actions) bei Tag `v*`: Builds für Windows (x64, arm64), Linux (x64, arm64), macOS (Universal); Artefakte mit SHA-256-Prüfsummen.
- Pakete: Windows-Installer (MSI via `cargo-wix` oder `cargo-packager`, Lizenz prüfen) + winget-Manifest; Linux AppImage, `.tar.gz`, AUR-PKGBUILD (`franko-bin`), optional Flatpak-Manifest; macOS `.dmg` (unsigniert, Gatekeeper-Hinweis in Hilfe und Release-Notes).
- Automatisches Update: nur Hinweis auf neue Version (Abfrage GitHub Releases, abschaltbar), keine Selbstaktualisierung in V1.
- Leistungsziele messen und dokumentieren: Kaltstart < 500 ms, Ordnerwechsel < 100 ms, Mail anzeigen < 50 ms, Speicher im Leerlauf mit 3 Konten notieren.
- Abschluss-Audit: Barrierefreiheit/Tastatur, Sicherheit (externe Inhalte, Secrets, Logs), Lizenzliste.
- Anwenderhilfe vollständig durchgesehen, Screenshots aus der echten App ersetzen die Konzept-Bilder, Hinweis „in Entwicklung“ entfernt.
- Markenrecherche „Franko“ in TMview (DPMA, EUIPO u. a.; Klassen 9 und 42) vor der Ankündigung.
- `CHANGELOG.md`, Release-Notes, README-Status aktualisieren.

## Abnahmekriterien

- [ ] Tag `v1.0.0` erzeugt alle Artefakte ohne Handarbeit. – Vorbereitet (17.12.2026): `.github/workflows/release.yml` baut Windows x64/ARM64 (MSI, ZIP), Linux x86_64/aarch64 (AppImage, tar.gz), macOS Universal (`.dmg`) und `SHA256SUMS`, füllt PKGBUILD und winget-Manifeste; Skripte unter `packaging/`, Ablauf in [`docs/plan/RELEASE.md`](../RELEASE.md), Entscheidungen in [ADR 0019](../../adr/0019-pakete-und-release.md). Lokal geprüft: tar.gz, AUR-Paket (`makepkg`), Manifeste, Starter und Metainfo. **Erster Probelauf grün** (17.12.2026, Lauf 50059112965, Push auf `main`): alle sechs Pakete einschließlich Windows ARM64 und AppImage aarch64, `SHA256SUMS`, gefüllte Manifeste. **Release 0.9.0 veröffentlicht** (Lauf 50069550937): zehn Dateien und `SHA256SUMS` auf <https://github.com/rellit/franko/releases/tag/v0.9.0>, CI auf allen drei Systemen grün; tar.gz geprüft und gestartet, AUR-Paket lokal aus dem Release gebaut (`publish.sh franko-bin 0.9.0 --dry-run`). Danach Publish von Hand (Lauf 50084691821, beide Jobs grün): AUR `franko-bin 0.9.0-1` veröffentlicht (Prüfsummen = `SHA256SUMS`), winget-Pull-Request [microsoft/winget-pkgs#509573](https://github.com/microsoft/winget-pkgs/pull/509573) angelegt, CLA zugestimmt, inzwischen durch neuere Versionen ersetzt. Stand 23.12.2026: 0.11.0 veröffentlicht; AUR-Push und winget-Pull-Request [microsoft/winget-pkgs#515339](https://github.com/microsoft/winget-pkgs/pull/515339) kamen ohne Handarbeit aus `publish.yml` (Lauf 51349358562), der Pull Request für 0.10.2 ist geschlossen. Für 1.0.0 offen: ohne Handarbeit heißt auch AUR-Push und winget-PR aus `publish.yml`.
- [ ] Installation und Start auf frischen Systemen: Windows 11, Ubuntu LTS, Arch, Fedora, macOS (aktuell und Vorversion) – Checkliste abgehakt. – Checkliste angelegt: [`docs/plan/checklisten/installation-m15.md`](../checklisten/installation-m15.md), Windows und Linux von Tim bestätigt (23.12.2026), **macOS offen**.
- [x] Alle Leistungsziele erreicht oder Abweichung begründet und als Issue erfasst. – [`docs/plan/LEISTUNG.md`](../LEISTUNG.md): Start bis erstes Bild 151–162 ms, Ordnerwechsel flach 32–57 ms und als Konversationen 90–95 ms bei 100 000 Mails, Mail anzeigen unter 0,3 ms. Kaltstart, Start mit drei Konten, Speicher, Windows und macOS von Tim ohne Zahlen abgenommen („passt“, 23.12.2026).
- [ ] Hilfe enthält keine Platzhalter mehr; Link-Check grün; jeder Menüpunkt der App ist beschrieben. – `erste-schritte/installation.mdx` (de/en) nennt die echten Paketnamen, `npm run build` grün; Komplett-Review steht aus.
- [ ] Keine offenen Issues mit Label `datenverlust` oder `sicherheit`. – nicht geprüft.

## Tests

Gesamter Testlauf inkl. Integration und Benchmarks; manuelle Abnahme-Checkliste.

## Anwenderhilfe

Komplett-Review, `erste-schritte/installation.mdx` mit echten Paketnamen (erledigt: MSI, winget `rellit.Franko`, ZIP, AUR `franko-bin`, AppImage, tar.gz, `.dmg` mit Gatekeeper-Hinweis, `SHA256SUMS`).

## Offene Punkte

- Signierung (Windows Authenticode, Apple Developer ID) bewusst erst nach V1.
- **Von Hand, Maintainer:**
  - Markenrecherche „Franko“ – erledigt (23.12.2026): nichts gefunden, der Name steht.
  - Prüfung unter **macOS** nach [`checklisten/installation-m15.md`](../checklisten/installation-m15.md), Abschnitt „Was noch zu tun ist“. Windows und Linux sind bestätigt.
  - Version in `Cargo.toml` auf 1.0.0, `CHANGELOG.md` „Unreleased“ → `[1.0.0]`, Release-Eintrag in der Metainfo, dann Tag `v1.0.0` setzen und pushen (`docs/plan/RELEASE.md`).
  - winget-Pull-Request [microsoft/winget-pkgs#515548](https://github.com/microsoft/winget-pkgs/pull/515548) (0.12.0, 23.12.2026) hat den für 0.11.0 ersetzt. `WINGET_PUBLISH` steht seitdem auf `false`, damit ein späteres Release ihn nicht verdrängt. Zu tun: Ergebnis der Prüfung ansehen; nach der Aufnahme wieder einschalten (`RELEASE.md`).
  - Geschlossener winget-Pull-Request [microsoft/winget-pkgs#515339](https://github.com/microsoft/winget-pkgs/pull/515339) (0.11.0): Installation in Ordnung, aber Franko stürzte beim Probestart auf der ARM64-Testmaschine ab (`Validation-Executable-Error`; Protokoll: `wgpu` „Surface::configure: Invalid surface“, Exit-Code 101). Iced weicht nur auf Software aus, wenn es keinen Grafikadapter findet. Behoben in 0.12.0: Neustart mit Software-Darstellung (`franko-app/src/graphics.rs`). Auf GitHubs Windows 11 ARM64 trat der Absturz mit 0.11.0 nicht auf; ob die Behebung auf der Testmaschine greift, zeigt erst die Prüfung des Antrags für 0.12.0. Ob ältere Anträge denselben Grund hatten, ist nicht geprüft.
  - Issue für „Ordnerwechsel als Konversationen“ – nicht mehr nötig, Ziel erreicht (23.12.2026).
- **Entscheidungen (17.12.2026, Tim):** AppImage-Laufzeit mit libfuse (LGPL-2.1) freigegeben; Release 0.9.0 direkt auf GitHub; AUR und winget wie bei Strax automatisch (`publish.yml`, ADR 0019).
- **`mailto:`-Handler – entschieden (23.12.2026):** Starter und MSI melden Franko an, macOS folgt später ([ADR 0024](../../adr/0024-mailto-links.md)). Nebenbefund: Ein zweiter Start ohne Link öffnet ein zweites Franko auf demselben Cache; ob er stattdessen das laufende Fenster holen soll, ist offen.
- **In der App – erledigt (17.12.2026):** Programmsymbol in `franko.exe` (`build.rs` schreibt `packaging/icons/franko.ico` als `.res`, ohne Build-Abhängigkeit, Weg wie bei Strax), Fenstersymbol für alle Fenster (aus `desktop::icon`), Wayland-App-ID `franko` (`desktop::APP_ID`, passend zu `franko.desktop`), Hinweis `desktop-entry` in Linux-Benachrichtigungen, AppUserModelID `rellit.Franko` am Startmenü-Eintrag des MSI und in Windows-Benachrichtigungen (nur wenn der Eintrag existiert; ZIP-Installationen behalten die Vorgabe). **Ungeprüft unter Windows** (hier kein Windows-Build möglich): Symbol in Explorer/Taskleiste, Benachrichtigungen als „Franko“ – gehört in die Installations-Checkliste. Kontakte des Systems unter macOS brauchen später `NSContactsUsageDescription` in `packaging/macos/Info.plist`.
- **Hinweis auf neue Versionen – erledigt:** **Einstellungen → Allgemein → Nach Updates suchen** (Voreinstellung an); beim Start nach 5 s eine Abfrage `api.github.com/repos/rellit/franko/releases/latest` (`updates.rs`, `User-Agent: franko/<Version>`), nur Tags `v<x.y.z>`, keine Vorabversionen; Hinweis rechts in der Statusleiste öffnet die Release-Seite, ✕ blendet ihn aus. Tests fragen nie im Netz (`with_update_check` nur in `lib::run`). Datenschutzerklärung (Ziffer 8) und Hilfe nachgezogen. Solange das Repository privat ist oder kein Release `v*` hat, antwortet GitHub mit 404 – der Hinweis bleibt dann still.
- **Audit (Ausschnitt, 17.12.2026):** Protokoll – alle `tracing`-Aufrufe durchgesehen: keine Inhalte, Adressen nur gekürzt, keine Passwörter/Tokens (Token-Fehler loggen nur den Servertext); `tests/crypto.rs` schneidet das Protokoll bis TRACE mit und findet keinen entschlüsselten Text. Externe Inhalte, Secrets und Lizenzliste wie in M05/M13/M14 geprüft (`cargo deny`, `cargo xtask licenses`). Barrierefreiheit/Tastatur: offen (Durchgang mit Screenreader steht aus).
- **Flatpak:** kein Manifest angelegt (offline vendorte Crates mit `flatpak-cargo-generator`, Portale für Secret Service und Benachrichtigungen, Flathub-Prüfung) – nach 1.0.
- **Leistung:** abgenommen, siehe Kriterium oben.
