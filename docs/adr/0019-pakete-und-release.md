# 0019 – Pakete und Release: WiX 5 ohne WixUI, appimagetool, hdiutil; Namen und Kennungen

- **Status:** angenommen (17.12.2026: AppImage-Laufzeit freigegeben, AUR und winget automatisch; 23.12.2026: mailto-Handler entschieden, siehe [0024](0024-mailto-links.md))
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

Franko selbst linkt nichts aus der Laufzeit; sie ist ein eigenes Programm, das das Abbild einhängt und Franko startet (Aggregation). Trotzdem liefert die AppImage-Datei LGPL-Code aus. **Freigegeben** von Tim am 17.12.2026 als Ausnahme nur für die AppImage-Laufzeit (wie die Einzelfreigaben in `deny.toml`); für Crates und alles, was in `franko` selbst landet, bleibt LGPL verboten.

## Optionen: macOS

`lipo` aus beiden Targets, `Franko.app` von Hand (Info.plist in `packaging/macos/`), `.dmg` mit `hdiutil` (Apple-Werkzeuge des Runners, nichts davon im Paket). `cargo-bundle`/`cargo-packager` brächten nichts, was diese 20 Zeilen nicht schon tun.

## Entscheidung

Pakete werden mit eigenen Skripten unter `packaging/<System>/package.sh` gebaut, die auch lokal laufen: WiX 5.0.2 ohne Erweiterungen für das MSI, appimagetool/type2-runtime mit festen Prüfsummen für die AppImage, `lipo`/`codesign -s -`/`hdiutil` für das `.dmg`. Dazu:

- **Dateinamen** einheitlich `franko-<Version>-<System>-<Architektur>.<Endung>` (`windows-x86_64.msi`, `linux-aarch64.AppImage`, `macos-universal.dmg`, …) und `SHA256SUMS`. Architekturen heißen wie bei Rust `x86_64`/`aarch64`.
- **Kennungen:** winget `rellit.Franko`, AUR `franko-bin`, AppStream `org.franko_mail.Franko` (Domain, Bindestrich → Unterstrich), macOS `org.franko-mail.Franko` (dort sind Unterstriche nicht erlaubt), MSI-Hersteller „rellit“, fester MSI-UpgradeCode `E52E6786-8BE1-431A-9A13-2EA31DEC2EA2` für x64 und arm64.
- **macOS ad hoc signiert:** keine Developer ID, keine Notarisierung (bleibt „unsigniert“ im Sinne des Konzepts). Ohne Ad-hoc-Signatur startet auf Apple Silicon nichts, und macOS meldet das Bundle als „beschädigt“ statt als „nicht verifiziert“.
- **mailto-Handler:** in Starter und MSI angemeldet (23.12.2026, [ADR 0024](0024-mailto-links.md)); in der Info.plist noch nicht.
- **Tag = Version:** Der Workflow bricht ab, wenn der Tag nicht `v` + Version aus `Cargo.toml` ist.
- **AUR und winget automatisch** (geändert am 17.12.2026, Auftrag Tim: „orientiere dich an Strax“): Nach dem Release ruft `release.yml` den Workflow `publish.yml` auf. `packaging/aur/publish.sh` (von Strax) baut `franko-bin` in einem Arch-Container und pusht ins AUR; `packaging/winget/submit.sh` öffnet den Pull Request bei `microsoft/winget-pkgs` selbst – auch für das erste Release, das `vedantmgoyal9/winget-releaser` (Strax) nicht kann, weil es nur schon aufgenommene Pakete aktualisiert. Beides schalten Repository-Variablen ein (`AUR_PUBLISH`, `WINGET_PUBLISH`); Secrets und Ablauf in `docs/plan/RELEASE.md`. Die gefüllten Manifeste liegen weiter als Artefakt am Lauf.
- **Probelauf von selbst:** Ein Push auf `main`, der `packaging/` oder die Release-Workflows ändert, startet `release.yml` ohne Tag (nur Artefakte).
- **Direkt veröffentlicht:** Ein Tag `v*` veröffentlicht das Release sofort (kein Entwurf wie bei Strax); 0.9.0 ist das erste (Auftrag Tim, 17.12.2026).
- **Windows ohne Visual C++ Redistributable** (ergänzt am 21.12.2026, nach 0.10.1): `franko.exe` bindet die C-Laufzeit statisch ein (`-C target-feature=+crt-static` für `cfg(all(windows, target_env = "msvc"))` in `.cargo/config.toml`). Bis 0.10.1 importierte sie `VCRUNTIME140.dll` und startete auf Systemen ohne das Redistributable nicht („VCRUNTIME140.dll nicht gefunden“). Die Alternative, das Redistributable mitzuliefern (Installer als Bootstrapper oder die veralteten Merge-Module), scheidet aus: Das MSI bräuchte eine Custom Action oder ein Bundle, und das portable ZIP bliebe ohne. Lizenz: Die statische Laufzeit gehört zur MSVC-Toolchain wie der Startcode, den jeder MSVC-Build ohnehin statisch einbindet; Microsoft sieht das statische Einbinden als Weg der Verteilung vor. Sie fällt damit nicht unter die Lizenz-Policy für Abhängigkeiten (wie `kernel32.dll` oder libSystem). Die Universal CRT gehört ab Windows 10 zum System, wird mit `crt-static` aber ebenfalls eingebunden. `packaging/windows/package.sh` liest die Importe mit `llvm-readobj` und bricht ab, wenn `VCRUNTIME*`/`MSVCP*` dabei ist.
- **Programmsymbole** aus `docs/design/logo.svg` mit `cargo xtask icons` (resvg, Apache-2.0 OR MIT; schon über Iced im Baum), eingecheckt unter `packaging/icons/`.

## Folgen

- Neu: `packaging/` (Skripte, WXS, Info.plist, Starter, Metainfo, PKGBUILD, winget-Vorlagen, Symbole), `docs/plan/RELEASE.md`, `.github/workflows/release.yml` neu aufgebaut.
- Anwenderhilfe `erste-schritte/installation.mdx` (de/en) nennt die echten Dateinamen; `docs/plan/HILFE-ANNAHMEN.md` ist angepasst (statt `Franko-<Version>-x86_64.AppImage`).
- In der App (M15, erledigt): Symbol in `franko.exe`, Fenstersymbol, Wayland-App-ID `franko` passend zu `franko.desktop`, AppUserModelID `rellit.Franko` am Startmenü-Eintrag des MSI und in Windows-Benachrichtigungen.
- Konzept: Abschnitt „Plattformen und Auslieferung“ verweist auf diese ADR.
