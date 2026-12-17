# Releases

Wie aus einem Tag die Pakete für Windows, Linux und macOS werden und wie sie ins AUR und zu winget kommen. Entscheidungen dahinter: [ADR 0019](../adr/0019-pakete-und-release.md). Meilensteine bekommen kein GitHub-Release; sie werden lokal mit `cargo xtask release franko-MNN` gebaut.

## Was ein Release enthält

`.github/workflows/release.yml` baut auf GitHub-Runnern und hängt alles an das GitHub-Release des Tags:

| Datei | System | Inhalt |
| --- | --- | --- |
| `franko-<v>-windows-x86_64.msi`, `…-aarch64.msi` | Windows 10/11 | Installer für alle Benutzer nach `Program Files\Franko`, Eintrag im Startmenü; ohne eigene Dialoge (ADR 0019). Grundlage für winget |
| `franko-<v>-windows-x86_64.zip`, `…-aarch64.zip` | Windows | portabel: `franko.exe`, `LICENSE.txt`, `THIRD-PARTY-LICENSES.html` |
| `franko-<v>-linux-x86_64.AppImage`, `…-aarch64.AppImage` | Linux ab glibc 2.35 | läuft ohne Installation |
| `franko-<v>-linux-x86_64.tar.gz`, `…-aarch64.tar.gz` | Linux | Präfix-Baum `bin/franko`, `share/applications`, `share/icons/hicolor`, `share/metainfo`; Grundlage für `franko-bin` im AUR |
| `franko-<v>-macos-universal.dmg` | macOS 11+ | `Franko.app` (Apple Silicon und Intel, ad hoc signiert, nicht notarisiert) und Verknüpfung auf „Programme“ |
| `SHA256SUMS` | – | Prüfsummen aller Dateien |

Jedes Paket enthält `LICENSE` und `THIRD-PARTY-LICENSES.html` (`cargo about generate about.hbs`); dieselbe Liste ist im Dialog **Über Franko** eingebettet.

Der Text des Releases ist der Abschnitt `## [<Version>]` aus `CHANGELOG.md`, darunter `packaging/release-notes.md` (Downloads, SmartScreen- und Gatekeeper-Hinweis, Prüfsummen). Versionen mit Bindestrich (`1.0.0-rc.1`) werden Vorabversionen.

## Jobs des Workflows

| Job | Runner | Was er tut |
| --- | --- | --- |
| `prepare` | ubuntu-24.04 | Tag gegen Version in `Cargo.toml` prüfen; `cargo xtask licenses --check` (cargo deny + eingebettete Liste aktuell); `THIRD-PARTY-LICENSES.html`; Starter und Metainfo prüfen (`desktop-file-validate`, `appstreamcli`); Release-Text |
| `linux` | ubuntu-22.04, ubuntu-22.04-arm | Release-Build, `packaging/linux/package.sh` → tar.gz und AppImage |
| `windows` | windows-latest (x64 nativ, aarch64 quer) | Release-Build mit `--target`, WiX 5.0.2, `packaging/windows/package.sh` → ZIP und MSI (mit ICE-Prüfung) |
| `macos` | macos-latest | Build für `aarch64-apple-darwin` und `x86_64-apple-darwin`, `packaging/macos/package.sh` → `lipo`, `Franko.app`, `.dmg` |
| `release` | ubuntu-latest | `SHA256SUMS`, `packaging/fill-manifests.sh` → Artefakt `manifests` (PKGBUILD, winget-Manifeste, `SHA256SUMS`), GitHub-Release |

Die Skripte unter `packaging/` laufen auch lokal (Aufruf im Kopf jedes Skripts); unter Linux z. B. ohne AppImage: `VERSION=1.0.0 FRANKO_SKIP_APPIMAGE=1 packaging/linux/package.sh target/release/franko x86_64 target/licenses.html dist`.

## Ablauf eines Releases

1. **Probelauf:** *Actions → Release → Run workflow* auf `main`, Tag leer lassen. Baut alle Pakete ohne Release; sie liegen als Artefakte am Lauf. Nach jeder Änderung unter `packaging/` oder an `release.yml` vor dem Tag so prüfen – der Workflow ist bisher nie gelaufen.
2. Version in `Cargo.toml` (`[workspace.package] version`) setzen, `Cargo.lock` mit `cargo check` nachziehen.
3. In `CHANGELOG.md` den Abschnitt `[Unreleased]` in `## [1.0.0] - JJJJ-MM-TT` umbenennen (Einträge einzeilig: GitHub zeigt jeden Zeilenumbruch).
4. In `packaging/linux/org.franko_mail.Franko.metainfo.xml` unter `<releases>` einen Eintrag `<release version="1.0.0" date="JJJJ-MM-TT"/>` ergänzen.
5. Nur bei 1.0.0: In der Hilfe den Hinweis „In Entwicklung“ auf der Startseite (`site/src/content/docs/index.mdx`, `en/index.mdx`) und den Satz „Franko befindet sich in Entwicklung …“ in `erste-schritte/installation.md` (de/en) entfernen – die Seite geht mit dem Push live.
6. Committen, Tag setzen und pushen:

   ```sh
   git tag v1.0.0
   git push origin main v1.0.0
   ```

7. Release prüfen: Pakete laden, Prüfsummen vergleichen, Installation nach `checklisten/installation-m15.md` auf frischen Systemen.
8. AUR und winget (unten) mit dem Artefakt `manifests` des Laufs.

Ein Release für einen vorhandenen Tag lässt sich nachholen: *Run workflow* mit Tag und **publish**.

## AUR: `franko-bin`

Das PKGBUILD liegt als Vorlage in `packaging/aur/PKGBUILD`; der Workflow setzt `pkgver` und die Prüfsummen und legt es unter `aur/franko-bin/PKGBUILD` ins Artefakt `manifests`. Vorabversionen gehen nicht ins AUR.

Einmalig: AUR-Konto mit SSH-Schlüssel anlegen, prüfen, dass der Name frei ist (<https://aur.archlinux.org/packages?K=franko>). Ein Paket, das es noch nicht gibt, legt der erste Push an.

Je Release (auf einem Arch-System):

```sh
git clone ssh://aur@aur.archlinux.org/franko-bin.git
cp <Artefakt>/aur/franko-bin/PKGBUILD franko-bin/
cd franko-bin
makepkg --syncdeps --cleanbuild     # lädt das tar.gz, prüft die Summe, baut
namcap PKGBUILD ./*.pkg.tar.*       # optional
makepkg --printsrcinfo > .SRCINFO
git add PKGBUILD .SRCINFO
git commit -m "Update auf 1.0.0-1"
git push
```

Ändert sich nur das PKGBUILD einer schon veröffentlichten Version, `pkgrel` erhöhen.

## winget: `rellit.Franko`

winget nimmt Pakete nur über einen Pull Request an [`microsoft/winget-pkgs`](https://github.com/microsoft/winget-pkgs) auf. Die Vorlagen liegen in `packaging/winget/` (Versions-, Installer- und zwei Beschreibungs-Manifeste, en-US und de-DE); der Workflow füllt Version, Datum und die SHA-256 der MSI und legt sie unter `winget/manifests/r/rellit/Franko/<v>/` ins Artefakt `manifests` – schon mit dem Pfad, den sie im winget-Repository brauchen. Vorabversionen gehen nicht zu winget.

Einreichen (von Hand, auf Windows):

1. Manifeste prüfen: `winget validate --manifest manifests\r\rellit\Franko\1.0.0`
2. Probeinstallation (als Administrator): `winget settings --enable LocalManifestFiles`, dann `winget install --manifest manifests\r\rellit\Franko\1.0.0`; Franko starten, über **Einstellungen → Apps** wieder entfernen.
3. `microsoft/winget-pkgs` forken, den Ordner `manifests/r/rellit/Franko/1.0.0/` hineinkopieren, Pull Request mit der Checkliste der PR-Vorlage öffnen. Alternativ in einem Schritt: `wingetcreate submit --token <PAT> manifests\r\rellit\Franko\1.0.0`.
4. Die Prüfung von Microsoft (Validierung, Installation in einer VM) abwarten; Rückfragen erscheinen im Pull Request.

Spätere Versionen gehen genauso, oder mit `wingetcreate update rellit.Franko --version <v> --urls "<URL x64.msi>|x64" "<URL aarch64.msi>|arm64" --submit`. Automatisieren lässt es sich wie bei Strax (`vedantmgoyal9/winget-releaser` in einem eigenen Workflow), sobald das Paket einmal aufgenommen ist.

Das MSI ist dafür gebaut: fester `UpgradeCode` in `packaging/windows/franko.wxs` (nie ändern), neuer `ProductCode` je Version, stille Installation mit `msiexec /i … /qn`.

## Werkzeuge und ihre Lizenzen

Nur Bauwerkzeuge; ausgeliefert wird nichts davon, außer wo vermerkt.

| Werkzeug | Version | Lizenz | Wofür |
| --- | --- | --- | --- |
| WiX Toolset | 5.0.2 | MS-RL | MSI bauen und prüfen. Ohne Erweiterungen, damit kein WiX-Code ins MSI kommt. Ab Version 6 verlangt WiX die Zustimmung zur EULA der „Open Source Maintenance Fee“ |
| appimagetool | 1.9.1 | MIT | AppImage bauen, fest mit SHA-256 in `packaging/linux/package.sh` |
| AppImage-Laufzeit (type2-runtime) | 20251108 | MIT, darin statisch libfuse 3 (LGPL-2.1) und squashfuse (BSD-2-Clause) | **wird ausgeliefert** (Kopf jeder AppImage); Freigabe offen, ADR 0019 |
| `lipo`, `codesign`, `hdiutil`, `plutil` | macOS-Runner | Apple | Universal-Binary, Ad-hoc-Signatur, Disk-Image |
| cargo-about | 0.9.3 | MIT/Apache-2.0 | `THIRD-PARTY-LICENSES.html`, eingebettete Liste |
| cargo-deny | aktuell | MIT/Apache-2.0 | Lizenz-Policy |
| resvg (in `xtask`) | 0.45 | Apache-2.0 OR MIT | `cargo xtask icons` |
| GitHub Actions: checkout, upload/download-artifact, rust-toolchain, rust-cache, install-action, action-gh-release | v2/v4 | MIT | Workflow |

Neue Versionen von appimagetool und Laufzeit: URL und Prüfsumme in `packaging/linux/package.sh` ändern; GitHub zeigt die SHA-256 jeder Release-Datei an.

## Signieren

Bewusst erst nach V1 (Konzept). Ohne Signatur warnen Windows (SmartScreen) und macOS (Gatekeeper) beim ersten Start; Hilfe (`erste-schritte/installation.md`) und Release-Text sagen, wie man trotzdem startet. Die macOS-App bekommt nur eine Ad-hoc-Signatur, ohne die sie auf Apple Silicon nicht liefe. Kandidaten für später: SignPath Foundation oder Azure Trusted Signing (Windows: `franko.exe` vor dem Packen und das MSI), Apple Developer ID mit Notarisierung (macOS).

## Programmsymbole

`cargo xtask icons` rechnet aus `docs/design/logo.svg` alle Symbole nach `packaging/icons/` (PNG 16–512 px und SVG für Linux, `franko.ico`, `franko.icns`). Nach einer Änderung am Logo neu erzeugen und einchecken.

## Offen

- Workflow noch nie gelaufen: erster Probelauf vor `v1.0.0` (siehe Ablauf, Schritt 1). Ungeprüft sind besonders der Querbau für Windows ARM64 (ring braucht clang), das ARM64-MSI und die AppImage auf `ubuntu-22.04-arm`.
- Freigabe AppImage-Laufzeit (LGPL) oder AppImage weglassen (ADR 0019).
- In der App (nicht Teil der Pakete): Symbol in `franko.exe` einbetten, Fenstersymbol, Wayland-App-ID und `StartupWMClass` passend zu `franko.desktop`, AppUserModelID für Windows-Benachrichtigungen.
- Flatpak-Manifest: nicht angelegt. Braucht Kennung `org.franko_mail.Franko` als Starter-Namen, Rust-Abhängigkeiten offline (`flatpak-cargo-generator`), Secret Service und Benachrichtigungen über Portale; als eigener Schritt nach 1.0.
- mailto-Handler: ob Franko sich als Mailprogramm anmeldet (Starter `MimeType=x-scheme-handler/mailto`, MSI-Registrierung, `CFBundleURLTypes`), ist nicht entschieden; die App müsste dafür `mailto:`-Argumente annehmen.
