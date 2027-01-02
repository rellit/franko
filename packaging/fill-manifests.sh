#!/usr/bin/env bash
# Füllt die Vorlagen für AUR und winget mit Version und Prüfsummen eines Releases.
#
# Aufruf (aus dem Wurzelordner des Repos):
#
#   packaging/fill-manifests.sh VERSION SHA256SUMS OUT
#
#   VERSION     Version ohne „v“, z. B. 1.0.0
#   SHA256SUMS  Prüfsummen des Releases (sha256sum-Format, Dateinamen wie in release.yml)
#   OUT         Zielordner
#
#   RELEASE_DATE  Datum des Releases (JJJJ-MM-TT) für winget; ohne Angabe heute
#
# Ergebnis:
#
#   OUT/aur/franko-bin/PKGBUILD                       aus packaging/aur/franko-bin/PKGBUILD
#   OUT/winget/manifests/r/rellit/Franko/VERSION/*.yaml  aus packaging/winget/
#
# Der winget-Ordner hat schon den Pfad, den er in microsoft/winget-pkgs braucht; die Kommentare
# der Vorlagen fallen weg, nur die Schemazeile bleibt. Vorabversionen
# (mit Bindestrich) gehen weder ins AUR noch zu winget: Dann schreibt das Skript nichts.
# Fehlt eine Prüfsumme, bricht es ab, statt eine Vorlage halb gefüllt zu lassen.

set -euo pipefail

version=${1:?Aufruf: fill-manifests.sh VERSION SHA256SUMS OUT}
sums=${2:?Aufruf: fill-manifests.sh VERSION SHA256SUMS OUT}
out=${3:?Aufruf: fill-manifests.sh VERSION SHA256SUMS OUT}

if ! [[ $version =~ ^[0-9]+(\.[0-9]+)*$ ]]; then
    echo "Vorabversion $version: keine Manifeste für AUR und winget."
    exit 0
fi

# Prüfsumme einer Datei aus SHA256SUMS („<hash>  <name>“ oder „<hash> *<name>“).
sum() {
    local hash
    hash=$(awk -v f="$1" '$2 == f || $2 == "*" f { print $1 }' "$sums")
    if ! [[ $hash =~ ^[0-9a-f]{64}$ ]]; then
        echo "keine Prüfsumme für $1 in $sums" >&2
        exit 1
    fi
    echo "$hash"
}

linux_x86_64=$(sum "franko-$version-linux-x86_64.tar.gz")
linux_aarch64=$(sum "franko-$version-linux-aarch64.tar.gz")
msi_x86_64=$(sum "franko-$version-windows-x86_64.msi")
msi_aarch64=$(sum "franko-$version-windows-aarch64.msi")
date=${RELEASE_DATE:-$(date -u +%Y-%m-%d)}

aur="$out/aur/franko-bin"
mkdir -p "$aur"
sed -e "s/^pkgver=.*/pkgver=$version/" \
    -e "s/^pkgrel=.*/pkgrel=1/" \
    -e "s/@SHA256_LINUX_X86_64@/$linux_x86_64/" \
    -e "s/@SHA256_LINUX_AARCH64@/$linux_aarch64/" \
    packaging/aur/franko-bin/PKGBUILD > "$aur/PKGBUILD"

winget="$out/winget/manifests/r/rellit/Franko/$version"
mkdir -p "$winget"
# Die Kommentare der Vorlagen sind für dieses Repo; in winget-pkgs bleibt nur die Schemazeile.
for template in packaging/winget/*.yaml; do
    sed -e '/^# yaml-language-server:/!{/^#/d}' \
        -e "s/@VERSION@/$version/g" \
        -e "s/@DATE@/$date/g" \
        -e "s/@SHA256_WINDOWS_X86_64_MSI@/${msi_x86_64^^}/" \
        -e "s/@SHA256_WINDOWS_AARCH64_MSI@/${msi_aarch64^^}/" \
        "$template" > "$winget/$(basename "$template")"
done

if grep -rn '@[A-Z0-9_]*@' "$aur" "$winget"; then
    echo "Platzhalter übrig (siehe oben)" >&2
    exit 1
fi
find "$out" -type f | sort
