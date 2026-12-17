#!/usr/bin/env bash
# macOS-Paket von Franko: Franko.app mit einem Universal-Programm (Apple Silicon und Intel) in
# einem Disk-Image.
#
# Aufruf (aus dem Wurzelordner des Repos):
#
#   VERSION=1.0.0 packaging/macos/package.sh BINARY_X86_64 BINARY_AARCH64 LICENSES OUT
#
#   BINARY_*  Release-Builds für beide Architekturen
#   LICENSES  THIRD-PARTY-LICENSES.html (cargo about, Job „prepare“ in release.yml)
#   OUT       Zielordner
#
# Ergebnis: OUT/franko-VERSION-macos-universal.dmg mit
#
#   Franko.app/Contents/Info.plist
#   Franko.app/Contents/MacOS/franko
#   Franko.app/Contents/Resources/franko.icns, LICENSE, THIRD-PARTY-LICENSES.html
#   Applications → /Applications (zum Hineinziehen)
#
# Unsigniert im Sinne des Konzepts: keine Developer ID, keine Notarisierung. Die App bekommt nur
# eine Ad-hoc-Signatur: Ohne Signatur läuft auf Apple Silicon gar kein Code, und ein geladenes
# Bundle, dessen Dateien keine Signatur abdeckt, meldet macOS als „beschädigt“ statt als „nicht
# verifiziert“. Mit Ad-hoc-Signatur gilt der Gatekeeper-Hinweis der Hilfe (Rechtsklick → Öffnen
# bzw. „Dennoch öffnen“).

set -euo pipefail

intel=$1 arm=$2 licenses=$3 out=$4
: "${VERSION:?VERSION fehlt (z. B. 1.0.0)}"

name="franko-$VERSION-macos-universal"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"
stage="$work/stage"
app="$stage/Franko.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

lipo -create -output "$app/Contents/MacOS/franko" "$intel" "$arm"
lipo -info "$app/Contents/MacOS/franko"
# CFBundleVersion nimmt nur Zahlen und Punkte: aus 1.0.0-rc.1 wird 1.0.0.
sed -e "s/@VERSION@/$VERSION/g" -e "s/@BUNDLE_VERSION@/${VERSION%%-*}/g" \
    packaging/macos/Info.plist > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
cp packaging/icons/franko.icns "$app/Contents/Resources/"
cp LICENSE "$app/Contents/Resources/"
cp "$licenses" "$app/Contents/Resources/THIRD-PARTY-LICENSES.html"

codesign --force --sign - "$app"
codesign --verify --strict --verbose=2 "$app"

ln -s /Applications "$stage/Applications"
dmg="$out/$name.dmg"
# hdiutil scheitert auf CI-Maschinen ab und zu mit „Resource busy“.
for attempt in 1 2 3; do
    if hdiutil create -volname "Franko $VERSION" -srcfolder "$stage" -fs HFS+ -format ULMO -ov "$dmg"; then
        break
    fi
    if [ "$attempt" = 3 ]; then
        exit 1
    fi
    sleep 10
done

ls -l "$out"
