#!/usr/bin/env bash
# Windows-Pakete von Franko: portables ZIP und MSI-Installer.
#
# Aufruf (Git Bash, aus dem Wurzelordner des Repos):
#
#   VERSION=1.0.0 packaging/windows/package.sh BINARY ARCH LICENSES OUT
#
#   BINARY    Release-Build (franko.exe)
#   ARCH      x86_64 oder aarch64
#   LICENSES  THIRD-PARTY-LICENSES.html (cargo about, Job „prepare“ in release.yml)
#   OUT       Zielordner
#
# Ergebnis: OUT/franko-VERSION-windows-ARCH.zip und OUT/franko-VERSION-windows-ARCH.msi.
# Braucht 7-Zip und das WiX Toolset 5 (`wix` mit WixToolset.UI.wixext) im PATH.
#
# Beide enthalten denselben Ordner:
#
#   franko.exe
#   LICENSE.txt
#   THIRD-PARTY-LICENSES.html

set -euo pipefail

binary=$1 arch=$2 licenses=$3 out=$4
: "${VERSION:?VERSION fehlt (z. B. 1.0.0)}"

case $arch in
    x86_64) msi_arch=x64 ;;
    aarch64) msi_arch=arm64 ;;
    *)
        echo "unbekannte Architektur: $arch" >&2
        exit 2
        ;;
esac

name="franko-$VERSION-windows-$arch"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"

# Portables ZIP.
root="$work/$name"
mkdir -p "$root"
cp "$binary" "$root/franko.exe"
cp LICENSE "$root/LICENSE.txt"
cp "$licenses" "$root/THIRD-PARTY-LICENSES.html"
(cd "$work" && 7z a -tzip -mx=9 -bd "$name.zip" "$name" > /dev/null)
mv "$work/$name.zip" "$out/"

# MSI. Die Lizenzseite des Installers will RTF.
rtf="$work/license.rtf"
{
    printf '{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0\\fswiss Segoe UI;}}\\f0\\fs18\n'
    sed -e 's/\\/\\\\/g' -e 's/{/\\{/g' -e 's/}/\\}/g' -e 's/$/\\par/' LICENSE
    printf '}\n'
} > "$rtf"
# WiX ist ein Windows-Programm und bekommt Windows-Pfade.
windows_path() { cygpath --windows --absolute "$1"; }
msi="$work/$name.msi"
wix build packaging/windows/franko.wxs \
    -arch "$msi_arch" \
    -ext WixToolset.UI.wixext \
    -d Version="${VERSION%%-*}" \
    -d StageDir="$(windows_path "$root")" \
    -d IconFile="$(windows_path packaging/icons/franko.ico)" \
    -d LicenseRtf="$(windows_path "$rtf")" \
    -o "$(windows_path "$msi")"
# Die ICE-Prüfungen von Windows Installer.
wix msi validate "$(windows_path "$msi")"
mv "$msi" "$out/"

ls -l "$out"
