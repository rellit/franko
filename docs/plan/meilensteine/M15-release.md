# M15 – Release 1.0

**Ziel:** Franko 1.0 ist für Windows, Linux und macOS installierbar, erreicht die Zielwerte und ist vollständig dokumentiert.

**Voraussetzungen:** alle vorherigen Meilensteine · **Konzept:** Phasen, Lizenzen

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

- [ ] Tag `v1.0.0` erzeugt alle Artefakte ohne Handarbeit. – Vorbereitet (17.12.2026): `.github/workflows/release.yml` baut Windows x64/ARM64 (MSI, ZIP), Linux x86_64/aarch64 (AppImage, tar.gz), macOS Universal (`.dmg`) und `SHA256SUMS`, füllt PKGBUILD und winget-Manifeste; Skripte unter `packaging/`, Ablauf in [`docs/plan/RELEASE.md`](../RELEASE.md), Entscheidungen in [ADR 0019](../../adr/0019-pakete-und-release.md). Lokal geprüft: tar.gz, AUR-Paket (`makepkg`), Manifeste, Starter und Metainfo. Der Workflow ist noch nie gelaufen – erst Probelauf (Actions → Release → Run workflow ohne Tag).
- [ ] Installation und Start auf frischen Systemen: Windows 11, Ubuntu LTS, Arch, Fedora, macOS (aktuell und Vorversion) – Checkliste abgehakt. – Checkliste angelegt: [`docs/plan/checklisten/installation-m15.md`](../checklisten/installation-m15.md), noch nicht abgehakt.
- [ ] Alle Leistungsziele erreicht oder Abweichung begründet und als Issue erfasst. – [`docs/plan/LEISTUNG.md`](../LEISTUNG.md): unter Linux erfüllt sind Start bis erstes Bild (151–162 ms, ohne Konto), Ordnerwechsel flach (32–56 ms bei 100 000 Mails) und Mail anzeigen (0,16–0,18 ms). Abweichung: Ordnerwechsel als Konversationen 307–322 ms (bekannt seit M06), Issue fehlt noch. Noch zu messen: echter Kaltstart, Start mit drei Konten, Speicher im Leerlauf, Windows und macOS.
- [ ] Hilfe enthält keine Platzhalter mehr; Link-Check grün; jeder Menüpunkt der App ist beschrieben. – `erste-schritte/installation.md` (de/en) nennt die echten Paketnamen, `npm run build` grün; Komplett-Review steht aus.
- [ ] Keine offenen Issues mit Label `datenverlust` oder `sicherheit`. – nicht geprüft.

## Tests

Gesamter Testlauf inkl. Integration und Benchmarks; manuelle Abnahme-Checkliste.

## Anwenderhilfe

Komplett-Review, `erste-schritte/installation.md` mit echten Paketnamen (erledigt: MSI, winget `rellit.Franko`, ZIP, AUR `franko-bin`, AppImage, tar.gz, `.dmg` mit Gatekeeper-Hinweis, `SHA256SUMS`).

## Offene Punkte

- Signierung (Windows Authenticode, Apple Developer ID) bewusst erst nach V1.
- **Von Hand, Maintainer:**
  - Markenrecherche „Franko“ in TMview (DPMA, EUIPO u. a.; Klassen 9 und 42) vor der Ankündigung.
  - Probelauf des Release-Workflows (Actions → Release → Run workflow ohne Tag); ungeprüft sind besonders der Querbau für Windows ARM64 (ring braucht clang), das ARM64-MSI und die AppImage auf `ubuntu-22.04-arm`.
  - Installation auf frischen Systemen nach [`checklisten/installation-m15.md`](../checklisten/installation-m15.md).
  - Version in `Cargo.toml` auf 1.0.0, `CHANGELOG.md` „Unreleased“ → `[1.0.0]`, Release-Eintrag in der Metainfo, dann Tag `v1.0.0` setzen und pushen (`docs/plan/RELEASE.md`).
  - winget: erste Einreichung von Hand (Pull Request an `microsoft/winget-pkgs` mit den Manifesten aus dem Artefakt `manifests`), AUR: `franko-bin` anlegen und pushen (`docs/plan/RELEASE.md`).
  - Issue für die Abweichung „Ordnerwechsel als Konversationen“ anlegen (`LEISTUNG.md`).
- **Entscheidungen, offen:**
  - Lizenz der AppImage-Laufzeit: type2-runtime enthält laut Projekt statisch libfuse 3 (LGPL-2.1); freigeben oder AppImage weglassen (ADR 0019).
  - `mailto:`-Handler: Starter, MSI und Info.plist melden Franko bewusst nicht als Mailprogramm an (siehe auch M14, Offene Punkte).
  - Release direkt veröffentlichen (so wie bisher) oder erst als Entwurf anlegen und von Hand freigeben (wie bei Strax). Mit dem Hinweis auf neue Versionen in der App sähen Nutzer ein fehlerhaftes Release sofort.
- **In der App** (nicht Teil der Pakete, `crates/franko-app`): Programmsymbol in `franko.exe` einbetten (Explorer, Taskleiste; Weg wie bei Strax: `.ico` als `.res` in `build.rs`), Fenstersymbol setzen, Wayland-App-ID `franko` passend zu `franko.desktop` (`StartupWMClass=franko`), AppUserModelID für Windows-Benachrichtigungen (sonst erscheinen sie als „Windows PowerShell“), Hinweis `desktop-entry` in Linux-Benachrichtigungen. Kontakte des Systems unter macOS brauchen dann `NSContactsUsageDescription` in `packaging/macos/Info.plist`.
- **Flatpak:** kein Manifest angelegt (offline vendorte Crates mit `flatpak-cargo-generator`, Portale für Secret Service und Benachrichtigungen, Flathub-Prüfung) – nach 1.0.
- **Leistung noch zu messen:** echter Kaltstart, Start mit drei Konten, Speicher im Leerlauf, Windows und macOS (`LEISTUNG.md`).
