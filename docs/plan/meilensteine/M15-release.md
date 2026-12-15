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

- [ ] Tag `v1.0.0` erzeugt alle Artefakte ohne Handarbeit.
- [ ] Installation und Start auf frischen Systemen: Windows 11, Ubuntu LTS, Arch, Fedora, macOS (aktuell und Vorversion) – Checkliste abgehakt.
- [ ] Alle Leistungsziele erreicht oder Abweichung begründet und als Issue erfasst.
- [ ] Hilfe enthält keine Platzhalter mehr; Link-Check grün; jeder Menüpunkt der App ist beschrieben.
- [ ] Keine offenen Issues mit Label `datenverlust` oder `sicherheit`.

## Tests

Gesamter Testlauf inkl. Integration und Benchmarks; manuelle Abnahme-Checkliste.

## Anwenderhilfe

Komplett-Review, `erste-schritte/installation.md` mit echten Paketnamen.

## Offene Punkte

- Signierung (Windows Authenticode, Apple Developer ID) bewusst erst nach V1.
