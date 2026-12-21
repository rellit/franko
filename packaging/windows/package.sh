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
# Braucht 7-Zip, das WiX Toolset 5 (`wix`, ohne Erweiterungen) und `llvm-readobj` (LLVM) im PATH.
#
# Vorher prüft es die Importe von BINARY: Die Visual-C++-Laufzeit (VCRUNTIME140.dll,
# MSVCP140.dll) muss statisch eingebunden sein (.cargo/config.toml), sonst startet Franko auf
# Systemen ohne „Visual C++ Redistributable“ nicht.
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

# Importierte DLLs; keine darf zur Visual-C++-Laufzeit gehören.
imports=$(llvm-readobj --coff-imports "$binary" | sed -n 's/^ *Name: //p' | sort -fu)
echo "Importierte DLLs von $binary:"
sed 's/^/  /' <<< "$imports"
if grep -Eiq '^(vcruntime|msvcp)[0-9]' <<< "$imports"; then
    echo "$binary braucht die Visual-C++-Laufzeit; sie muss statisch eingebunden sein (+crt-static, .cargo/config.toml)." >&2
    exit 1
fi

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

# MSI.
# WiX ist ein Windows-Programm und bekommt Windows-Pfade.
windows_path() { cygpath --windows --absolute "$1"; }
msi="$work/$name.msi"
wix build packaging/windows/franko.wxs \
    -arch "$msi_arch" \
    -d Version="${VERSION%%-*}" \
    -d StageDir="$(windows_path "$root")" \
    -d IconFile="$(windows_path packaging/icons/franko.ico)" \
    -o "$(windows_path "$msi")"
# Die ICE-Prüfungen von Windows Installer.
wix msi validate "$(windows_path "$msi")"
mv "$msi" "$out/"

ls -l "$out"
