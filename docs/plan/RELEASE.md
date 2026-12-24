# Releases

Wie aus einem Tag die Pakete für Windows, Linux und macOS werden und wie sie ins AUR und zu winget kommen. Entscheidungen dahinter: [ADR 0019](../adr/0019-pakete-und-release.md). Meilensteine bekommen kein GitHub-Release; sie werden lokal mit `cargo xtask release franko-MNN` gebaut.

## Was ein Release enthält

`.github/workflows/release.yml` baut auf GitHub-Runnern und hängt alles an das GitHub-Release des Tags:

| Datei | System | Inhalt |
| --- | --- | --- |
| `franko-<v>-windows-x86_64.msi`, `…-aarch64.msi` | Windows 10/11 | Installer für alle Benutzer nach `Program Files\Franko`, Eintrag im Startmenü; ohne eigene Dialoge (ADR 0019). Grundlage für winget |
| `franko-<v>-windows-x86_64.zip`, `…-aarch64.zip` | Windows | portabel: `franko.exe`, `LICENSE.txt`, `THIRD-PARTY-LICENSES.html` |
| `franko-<v>-linux-x86_64.AppImage`, `…-aarch64.AppImage` | Linux ab glibc 2.35 | läuft ohne Installation |
| `franko_<v>-1_amd64.deb`, `…_arm64.deb` | Debian 12, Ubuntu 22.04, Mint oder neuer | gebaut mit nFPM aus dem Baum des tar.gz (`packaging/linux/nfpm.yaml`); Grundlage für das Paket-Repository |
| `franko-<v>-1.x86_64.rpm`, `….aarch64.rpm` | Fedora, openSUSE | wie oben; am Release unsigniert, im Paket-Repository signiert |
| `franko-<v>-linux-x86_64.tar.gz`, `…-aarch64.tar.gz` | Linux | Präfix-Baum `bin/franko`, `share/applications`, `share/icons/hicolor`, `share/metainfo`; Grundlage für `franko-bin` im AUR |
| `franko-<v>-macos-universal.dmg` | macOS 11+ | `Franko.app` (Apple Silicon und Intel, ad hoc signiert, nicht notarisiert) und Verknüpfung auf „Programme“ |
| `SHA256SUMS` | – | Prüfsummen aller Dateien |

Jedes Paket enthält `LICENSE` und `THIRD-PARTY-LICENSES.html` (`cargo about generate about.hbs`); dieselbe Liste ist im Dialog **Über Franko** eingebettet.

Der Text des Releases ist der Abschnitt `## [<Version>]` aus `CHANGELOG.md`, darunter `packaging/release-notes.md` (Downloads, Windows- und Gatekeeper-Hinweis, Prüfsummen). Versionen mit Bindestrich (`1.0.0-rc.1`) werden Vorabversionen.

## Jobs des Workflows

| Job | Runner | Was er tut |
| --- | --- | --- |
| `prepare` | ubuntu-24.04 | Tag gegen Version in `Cargo.toml` prüfen; `cargo xtask licenses --check` (cargo deny + eingebettete Liste aktuell); `THIRD-PARTY-LICENSES.html`; Starter und Metainfo prüfen (`desktop-file-validate`, `appstreamcli`); Release-Text |
| `linux` | ubuntu-22.04, ubuntu-22.04-arm | Release-Build, `packaging/linux/package.sh` → tar.gz, deb, rpm und AppImage; `packaging/linux/test-packages.sh`: lintian, dann Installation, `--version` und Entfernen in Containern (Debian 12, Ubuntu 22.04/24.04, Fedora, openSUSE) |
| `windows` | windows-latest (x64 nativ, aarch64 quer) | Release-Build mit `--target` (C-Laufzeit statisch, `.cargo/config.toml`), WiX 5.0.2, `packaging/windows/package.sh` → Importe prüfen (`llvm-readobj`: keine `VCRUNTIME*`/`MSVCP*`), ZIP und MSI (mit ICE-Prüfung) |
| `macos` | macos-latest | Build für `aarch64-apple-darwin` und `x86_64-apple-darwin`, `packaging/macos/package.sh` → `lipo`, `Franko.app`, `.dmg` |
| `release` | ubuntu-latest | `SHA256SUMS`, `packaging/fill-manifests.sh` → Artefakt `manifests` (PKGBUILD, winget-Manifeste, `SHA256SUMS`), GitHub-Release |

Die Skripte unter `packaging/` laufen auch lokal (Aufruf im Kopf jedes Skripts); unter Linux z. B. ohne AppImage: `VERSION=1.0.0 FRANKO_SKIP_APPIMAGE=1 packaging/linux/package.sh target/release/franko x86_64 target/licenses.html dist`.

## Ablauf eines Releases

1. **Probelauf:** Läuft von selbst bei jedem Push auf `main`, der `packaging/` oder die Release-Workflows ändert; sonst *Actions → Release → Run workflow* auf `main`, Tag leer lassen. Baut alle Pakete ohne Release; sie liegen als Artefakte am Lauf. Vor dem Tag muss der letzte Probelauf grün sein.
2. Version in `Cargo.toml` (`[workspace.package] version`) setzen, `Cargo.lock` mit `cargo check` nachziehen.
3. In `CHANGELOG.md` den Abschnitt `[Unreleased]` in `## [1.0.0] - JJJJ-MM-TT` umbenennen (Einträge einzeilig: GitHub zeigt jeden Zeilenumbruch).
4. In `packaging/linux/org.franko_mail.Franko.metainfo.xml` unter `<releases>` einen Eintrag `<release version="1.0.0" date="JJJJ-MM-TT"/>` ergänzen.
5. Hilfe: Der Hinweis oben auf der Startseite (`site/src/content/docs/index.mdx`, `en/index.mdx`) nennt die Version aus `Cargo.toml` (`site/src/data/release.ts`); `pages.yml` baut die Seite beim Push neu. Prüfen, ob sein Text („Bis 1.0 …“) noch stimmt; bei 1.0.0 entfernen. Die Hinweise zu winget und zur Signatur hängen nicht an 1.0, sondern an diesen Bedingungen:
   - **winget:** Der Hinweis „kommt noch“ fällt erst weg, wenn `winget show rellit.Franko` auf einem Windows-PC das Paket findet. Dann alle Stellen gemeinsam ändern: `erste-schritte/installation.mdx` (de/en), `README.md`, `README.de.md` und die Tabelle in `packaging/release-notes.md`. Auch danach gilt: Smart App Control prüft unsignierte Programme aus winget genauso.
   - **Signatur:** Der Windows-Hinweis bleibt, bis die Pakete signiert sind. Er steht in `erste-schritte/installation.mdx`, `hilfe/faq.md` und `hilfe/fehlerbehebung.md` (de/en), `README.md`, `README.de.md` und `packaging/release-notes.md`. README und Release-Text verlinken auf den Abschnitt „Warum warnt Windows vor Franko?“; seine Überschrift (de/en) deshalb nicht ändern.
6. Committen, Tag setzen und pushen:

   ```sh
   git tag v1.0.0
   git push origin main v1.0.0
   ```

7. Release prüfen: Pakete laden, Prüfsummen vergleichen, Installation nach `checklisten/installation-m15.md` auf frischen Systemen.
8. AUR, winget und das Paket-Repository laufen danach von selbst (`publish.yml`, unten); den Pull Request bei winget-pkgs und das AUR-Paket ansehen.

Ein Release für einen vorhandenen Tag lässt sich nachholen: *Run workflow* mit Tag und **publish**.

## AUR, winget und Paket-Repository: `publish.yml`

Nach dem Release ruft `release.yml` den Workflow `.github/workflows/publish.yml` auf (wie bei Strax). Er gibt das Release weiter, soweit die Repository-Variablen es einschalten:

| Ziel | Variable | Secrets | Was passiert |
| --- | --- | --- | --- |
| AUR `franko-bin` und `franko` (aus den Quellen) | `AUR_PUBLISH` = `true` | `AUR_SSH_PRIVATE_KEY`, `AUR_USERNAME`, `AUR_EMAIL` | `packaging/aur/publish.sh` in einem Arch-Linux-Container: setzt `pkgver`, `pkgrel` und die Prüfsummen (lädt dazu die Linux-Pakete des Releases), baut zur Probe, prüft mit namcap, schreibt `.SRCINFO` und pusht ins AUR. Ein neues Paket legt der erste Push an |
| winget `rellit.Franko` | `WINGET_PUBLISH` = `true` | `WINGET_TOKEN` | `packaging/fill-manifests.sh` füllt die Vorlagen aus `SHA256SUMS` des Releases, `packaging/winget/submit.sh` legt bei Bedarf den Fork von `microsoft/winget-pkgs` an, schreibt die Manifeste als einen Commit auf einen eigenen Branch und öffnet den Pull Request – für das erste Release („New package“) genauso wie für spätere („Update“). Einen offenen Pull Request für dieselbe Version aktualisiert es; offene für ältere Versionen schließt es mit Verweis auf den neuen, damit die Moderatoren nur einen prüfen |
| apt, dnf, zypper: <https://packages.rellit.de> | `PACKAGES_PUBLISH` = `true` | `PACKAGES_TOKEN` | Stößt in [rellit/packages](https://github.com/rellit/packages) einen Neubau an. Dort werden deb und rpm der zwei neuesten Versionen von Strax und Franko geladen, geprüft, signiert, in Containern installiert und auf GitHub Pages veröffentlicht |

Vorabversionen gehen weder ins AUR noch zu winget oder ins Paket-Repository. Ist ein Ziel beim Release noch nicht eingerichtet, wird der Job übersprungen; nach dem Einrichten *Actions → Publish → Run workflow* mit dem Tag (z. B. `v0.9.0`) starten. Genauso nach einer Änderung an `packaging/aur/` oder `packaging/winget/`: der Lauf nimmt die Paketdateien des gewählten Branches. Änderungen am Paket gehören hierher, nicht ins AUR-Repository.

### Einrichtung (einmalig, *Settings → Secrets and variables → Actions*)

**AUR:**

1. Die Namen sind frei (geprüft am 17.12.2026: <https://aur.archlinux.org/packages?K=franko>).
2. SSH-Schlüssel: derselbe wie für Strax und mdnotes, solange alle Pakete zum selben AUR-Konto gehören. Sonst einen eigenen nur für die CI erzeugen (`ssh-keygen -t ed25519 -N '' -C 'franko release workflow' -f aur-franko`) und `aur-franko.pub` im AUR-Konto unter *My Account → SSH Public Key* zusätzlich eintragen (eine Zeile je Schlüssel).
3. Secrets `AUR_SSH_PRIVATE_KEY` (Inhalt der privaten Schlüsseldatei), `AUR_USERNAME` und `AUR_EMAIL` (Autor der AUR-Commits; ohne sie `github-actions[bot]`), Variable `AUR_PUBLISH` = `true`.

Lokal ohne Push prüfen (Arch Linux, nach dem Release): `packaging/aur/publish.sh franko-bin 0.9.0 --dry-run`. Den Host-Schlüssel des AUR hält `publish.sh` fest (Fingerabdruck mit <https://aur.archlinux.org> verglichen am 17.12.2026).

**Paket-Repository** (gemeinsam mit Strax, ADR 0025):

1. Feingranulares Token nur für `rellit/packages` mit *Contents: Read and write* → Secret `PACKAGES_TOKEN`. Ablaufdatum notieren.
2. Erst wenn das Repository läuft: Variable `PACKAGES_PUBLISH` = `true`.
3. Die Hilfe (`erste-schritte/installation.mdx`, de/en) nennt den Fingerabdruck des Signierschlüssels; bei einem neuen Schlüssel dort und auf der Startseite des Repositorys ändern.

**winget:**

1. Klassisches Personal Access Token des Kontos, von dem die Pull Requests kommen sollen (`rellit`), mit den Scopes `public_repo` und `workflow` (feingranulare Tokens können keine Pull Requests in fremde Repositories öffnen) → Secret `WINGET_TOKEN`.
2. Variable `WINGET_PUBLISH` = `true`.
3. Beim ersten Pull Request fragt der CLA-Bot von Microsoft nach der Zustimmung zum Contributor License Agreement: im Pull Request mit `@microsoft-github-policy-service agree` antworten (erledigt am 17.12.2026 in microsoft/winget-pkgs#509573; die Zustimmung gilt für das Konto, nicht je Pull Request). Der Bot setzt das Label `Needs-CLA` trotzdem manchmal neu, ein Moderator nimmt es wieder ab. Danach prüft Microsoft (Validierung, Installation in einer VM); Rückfragen kommen im Pull Request. `Validation-Executable-Error` heißt, dass das installierte Programm beim Probestart scheiterte; ohne `Validation-Completed` steht der Antrag nicht in der Liste der Moderatoren. Die Ausgabe des Programms steht im Prüfprotokoll: im Antrag unter *Checks → 10. Validation Completed* die `ArtifactDownloadUrl` (30 Tage gültig), darin `…-exeruninfo.json`.
4. Solange winget das Paket nicht hat, ist jedes Release wieder ein „New package“; `submit.sh` schließt dabei den Pull Request der Vorversion. Hat ein Moderator eine Version übernommen, heißen die nächsten „Update“.
5. Jeder Antrag braucht einen Moderator, und sie nehmen in der Regel die ältesten zuerst. In einer Stichprobe vom 23.12.2026 warteten neue Pakete meist 50–70 Tage, Updates meist 1–3 Stunden. Ein neuer Antrag je Release stellt ein noch nicht aufgenommenes Paket also wieder hinten an. Ist der offene Antrag in Ordnung, deshalb vor dem Tag `WINGET_PUBLISH` auf `false` setzen; nach der Aufnahme wieder auf `true` und *Actions → Publish → Run workflow* mit dem neuesten Tag starten.

Von Hand prüfen (auf Windows): `winget validate --manifest <Ordner>` und `winget install --manifest <Ordner>` mit dem Ordner `winget/manifests/r/rellit/Franko/<v>/` aus dem Artefakt `manifests` des Release-Laufs. Die Manifeste folgen Schema 1.28.

Das MSI ist dafür gebaut: fester `UpgradeCode` in `packaging/windows/franko.wxs` (nie ändern), neuer `ProductCode` je Version, stille Installation mit `msiexec /i … /qn`.

## Werkzeuge und ihre Lizenzen

Nur Bauwerkzeuge; ausgeliefert wird nichts davon, außer wo vermerkt.

| Werkzeug | Version | Lizenz | Wofür |
| --- | --- | --- | --- |
| WiX Toolset | 5.0.2 | MS-RL | MSI bauen und prüfen. Ohne Erweiterungen, damit kein WiX-Code ins MSI kommt. Ab Version 6 verlangt WiX die Zustimmung zur EULA der „Open Source Maintenance Fee“ |
| nFPM | 2.44.1 | MIT | deb und rpm bauen, fest mit SHA-256 in `packaging/linux/package.sh` |
| flatpak | Runner | LGPL-2.1+ | Flatpak-Bündel bauen (`packaging/linux/flatpak.sh`) |
| lintian, rpm, docker | Runner | GPL-2.0+/GPL-2.0/Apache-2.0 | deb und rpm prüfen (`packaging/linux/test-packages.sh`) |
| appimagetool | 1.9.1 | MIT | AppImage bauen, fest mit SHA-256 in `packaging/linux/package.sh` |
| AppImage-Laufzeit (type2-runtime) | 20251108 | MIT, darin statisch libfuse 3 (LGPL-2.1) und squashfuse (BSD-2-Clause) | **wird ausgeliefert** (Kopf jeder AppImage); als Ausnahme freigegeben (Tim, 17.12.2026, ADR 0019) |
| `lipo`, `codesign`, `hdiutil`, `plutil` | macOS-Runner | Apple | Universal-Binary, Ad-hoc-Signatur, Disk-Image |
| cargo-about | 0.9.3 | MIT/Apache-2.0 | `THIRD-PARTY-LICENSES.html`, eingebettete Liste |
| cargo-deny | aktuell | MIT/Apache-2.0 | Lizenz-Policy |
| resvg (in `xtask`) | 0.45 | Apache-2.0 OR MIT | `cargo xtask icons` |
| GitHub Actions: checkout, upload/download-artifact, rust-toolchain, rust-cache, install-action, action-gh-release | v2/v4 | MIT | Workflow |

Neue Versionen von nFPM, appimagetool und Laufzeit: URL und Prüfsumme in `packaging/linux/package.sh` ändern; GitHub zeigt die SHA-256 jeder Release-Datei an.

## Signieren

Bewusst erst nach V1 (Konzept). Ohne Signatur warnen Windows (SmartScreen) und macOS (Gatekeeper) beim ersten Start; Hilfe (`erste-schritte/installation.mdx`) und Release-Text sagen, wie man trotzdem startet. Die macOS-App bekommt nur eine Ad-hoc-Signatur, ohne die sie auf Apple Silicon nicht liefe. Kandidaten für später: SignPath Foundation oder Azure Trusted Signing (Windows: `franko.exe` vor dem Packen und das MSI), Apple Developer ID mit Notarisierung (macOS).

## Programmsymbole

`cargo xtask icons` rechnet aus `docs/design/logo.svg` alle Symbole nach `packaging/icons/` (PNG 16–512 px und SVG für Linux, `franko.ico`, `franko.icns`). Nach einer Änderung am Logo neu erzeugen und einchecken.

## Offen

- Workflow vor 0.9.0 nie gelaufen; der erste Probelauf und 0.9.0 sind der Test (Stand in der Meilenstein-Datei M15). Besonders unsicher: der Querbau für Windows ARM64 (ring braucht clang), das ARM64-MSI und die AppImage auf `ubuntu-22.04-arm`.
- Ungeprüft ohne Windows-Rechner: Symbol in Explorer und Taskleiste, Benachrichtigungen als „Franko“ (AppUserModelID am Startmenü-Eintrag), MSI-Installation von Hand und über winget.
- Flatpak (ADR 0026): `packaging/linux/flatpak.sh` baut das Bündel, veröffentlicht wird es über `rellit/packages`. Offen: Anmeldung mit OAuth2, Dateidialoge, KDE und ARM64 im Flatpak prüfen.
- mailto-Handler (ADR 0024): Starter und MSI melden Franko an. Mit 0.12.0 auf Windows prüfen, ob es unter „Standard-Apps“ erscheint und ein Klick im Browser das Fenster öffnet. macOS: noch nicht angemeldet.
