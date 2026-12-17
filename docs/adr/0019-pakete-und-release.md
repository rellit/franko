# 0019 – Pakete und Release: WiX 5 ohne WixUI, appimagetool, hdiutil; Namen und Kennungen

- **Status:** vorgeschlagen (Lizenzfrage AppImage-Laufzeit und mailto-Handler offen, siehe unten)
- **Datum:** 2026-12-17
- **Meilenstein:** M15

## Kontext

M15 verlangt bei einem Tag `v*` Pakete für Windows (x64, arm64), Linux (x64, arm64) und macOS (Universal) mit SHA-256-Prüfsummen: MSI + winget-Manifest, AppImage, `.tar.gz`, AUR-PKGBUILD `franko-bin`, unsigniertes `.dmg`. Die Meilenstein-Datei nennt für das MSI `cargo-wix` oder `cargo-packager`, „Lizenz prüfen“. Das Konzept sagt „Auslieferung wie bei Strax“ (gleicher Maintainer; dort gebaut mit WiX 5, appimagetool und hdiutil). Randbedingungen:

- **Lizenzen:** Was ausgeliefert wird, darf nur die zugelassenen Lizenzen enthalten (CLAUDE.md). Bauwerkzeuge, die nicht im Paket landen, sind frei wählbar.
- **Signieren:** Windows Authenticode und Apple Developer ID erst nach V1 (Entscheidung); macOS bleibt unsigniert.
- Kein Release-Lauf ist vor dem ersten Tag prüfbar außer von Hand auf GitHub (Probelauf).

## Optionen: MSI

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| `cargo-wix` | Rust-Werkzeug, Vorlage per `cargo wix init` | baut mit WiX 3 (veraltet, auf aktuellen Runnern nicht mehr sicher vorhanden); ARM64 über WiX 3.14 wenig erprobt | MIT/Apache-2.0; WiX 3: MS-RL |
| `cargo-packager` | ein Werkzeug für MSI, AppImage, DMG | lädt WiX 3 selbst; DMG/AppImage als Blackbox; weniger Kontrolle über Inhalt und Namen | MIT/Apache-2.0; WiX 3: MS-RL |
| **WiX 5 direkt** (`dotnet tool install wix --version 5.0.2`), eigene `franko.wxs` | bei Strax erprobt (ICE-Prüfung grün), `-arch arm64`, volle Kontrolle | eigene WXS pflegen | WiX: MS-RL (nur Bauwerkzeug) |

Alle drei bauen mit dem WiX Toolset (MS-RL). Ab WiX 6 verlangt das Projekt die Zustimmung zur EULA der „Open Source Maintenance Fee“; deshalb fest Version 5.0.2.

**WixUI:** Die Dialoge aus `WixToolset.UI.wixext` (Lizenzseite, Bilder, Custom Action „Lizenz drucken“) werden ins MSI eingebettet und stehen unter MS-RL. MS-RL ist nicht zugelassen → das MSI kommt **ohne WixUI** aus (nur die Fortschrittsanzeige von Windows Installer). Strax nutzt WixUI_Minimal; für Franko gilt die strengere Policy.

## Optionen: Linux

| Option | Vorteile | Nachteile | Lizenz |
| --- | --- | --- | --- |
| **appimagetool 1.9.1 + type2-runtime 20251108**, fest mit SHA-256 | wie Strax; statische Laufzeit braucht kein libfuse2 auf dem Zielsystem | die Laufzeit (Kopf jeder AppImage) ist laut Projekt statisch mit **libfuse 3 (LGPL-2.1)** und squashfuse (BSD-2-Clause) gebaut und wird mit ausgeliefert | appimagetool MIT, type2-runtime MIT, darin libfuse LGPL-2.1 |
| linuxdeploy | Plugins für Bibliotheken | Franko braucht keine gebündelten Bibliotheken; gleiche Laufzeit | MIT; Laufzeit wie oben |
| keine AppImage, nur tar.gz/AUR (später Flatpak) | ausgelieferter Code nur Franko | Konzept nennt AppImage ausdrücklich | – |

Franko selbst linkt nichts aus der Laufzeit; sie ist ein eigenes Programm, das das Abbild einhängt und Franko startet (Aggregation). Trotzdem liefert die AppImage-Datei LGPL-Code aus. **Offen für den Maintainer:** Freigabe der AppImage-Laufzeit als Ausnahme (wie die Einzelfreigaben in `deny.toml`) oder AppImage weglassen. Bis dahin baut der Workflow die AppImage wie im Konzept vorgesehen.

## Optionen: macOS

`lipo` aus beiden Targets, `Franko.app` von Hand (Info.plist in `packaging/macos/`), `.dmg` mit `hdiutil` (Apple-Werkzeuge des Runners, nichts davon im Paket). `cargo-bundle`/`cargo-packager` brächten nichts, was diese 20 Zeilen nicht schon tun.

## Entscheidung

Pakete werden mit eigenen Skripten unter `packaging/<System>/package.sh` gebaut, die auch lokal laufen: WiX 5.0.2 ohne Erweiterungen für das MSI, appimagetool/type2-runtime mit festen Prüfsummen für die AppImage, `lipo`/`codesign -s -`/`hdiutil` für das `.dmg`. Dazu:

- **Dateinamen** einheitlich `franko-<Version>-<System>-<Architektur>.<Endung>` (`windows-x86_64.msi`, `linux-aarch64.AppImage`, `macos-universal.dmg`, …) und `SHA256SUMS`. Architekturen heißen wie bei Rust `x86_64`/`aarch64`.
- **Kennungen:** winget `rellit.Franko`, AUR `franko-bin`, AppStream `org.franko_mail.Franko` (Domain, Bindestrich → Unterstrich), macOS `org.franko-mail.Franko` (dort sind Unterstriche nicht erlaubt), MSI-Hersteller „rellit“, fester MSI-UpgradeCode `E52E6786-8BE1-431A-9A13-2EA31DEC2EA2` für x64 und arm64.
- **macOS ad hoc signiert:** keine Developer ID, keine Notarisierung (bleibt „unsigniert“ im Sinne des Konzepts). Ohne Ad-hoc-Signatur startet auf Apple Silicon nichts, und macOS meldet das Bundle als „beschädigt“ statt als „nicht verifiziert“.
- **Kein mailto-Handler** in Starter, MSI und Info.plist, bis entschieden ist, ob Franko sich als Mailprogramm anbietet.
- **Tag = Version:** Der Workflow bricht ab, wenn der Tag nicht `v` + Version aus `Cargo.toml` ist.
- **AUR und winget von Hand:** Der Workflow füllt PKGBUILD und winget-Manifeste aus `SHA256SUMS` und legt sie als Artefakt ab; eingereicht wird von Hand (`docs/plan/RELEASE.md`). Automatisieren (wie Strax mit `publish.yml`) erst, wenn die Pakete einmal angenommen sind.
- **Programmsymbole** aus `docs/design/logo.svg` mit `cargo xtask icons` (resvg, Apache-2.0 OR MIT; schon über Iced im Baum), eingecheckt unter `packaging/icons/`.

## Folgen

- Neu: `packaging/` (Skripte, WXS, Info.plist, Starter, Metainfo, PKGBUILD, winget-Vorlagen, Symbole), `docs/plan/RELEASE.md`, `.github/workflows/release.yml` neu aufgebaut.
- Anwenderhilfe `erste-schritte/installation.md` (de/en) nennt die echten Dateinamen; `docs/plan/HILFE-ANNAHMEN.md` ist angepasst (statt `Franko-<Version>-x86_64.AppImage`).
- Offen für die App (nicht Teil dieser Entscheidung): Symbol in `franko.exe` einbetten (Explorer, Taskleiste), Fenstersymbol und Wayland-App-ID `franko` passend zu `franko.desktop`, AppUserModelID für Windows-Benachrichtigungen.
- Konzept: Abschnitt „Plattformen und Auslieferung“ verweist auf diese ADR.
