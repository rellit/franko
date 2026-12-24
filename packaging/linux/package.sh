#!/usr/bin/env bash
# Linux-Pakete von Franko: portables tar.gz, deb, rpm und AppImage.
#
# Aufruf (aus dem Wurzelordner des Repos):
#
#   VERSION=1.0.0 packaging/linux/package.sh BINARY ARCH LICENSES OUT
#
#   BINARY    Release-Build (target/release/franko)
#   ARCH      x86_64 oder aarch64
#   LICENSES  THIRD-PARTY-LICENSES.html (cargo about, Job „prepare“ in release.yml)
#   OUT       Zielordner
#
# Ergebnis: OUT/franko-VERSION-linux-ARCH.tar.gz und OUT/franko-VERSION-linux-ARCH.AppImage.
# Dazu deb und rpm mit den Dateinamen von nFPM (franko_VERSION-1_amd64.deb,
# franko-VERSION-1.x86_64.rpm); Inhalt und Abhängigkeiten stehen in nfpm.yaml.
# Mit FRANKO_SKIP_APPIMAGE=1 ohne AppImage (lokal ohne Download von appimagetool).
#
# Alle enthalten denselben Baum, ein Installationspräfix (zum Kopieren nach ~/.local oder
# /usr/local; Franko selbst braucht nur bin/franko, alles andere ist eingebettet):
#
#   bin/franko
#   share/applications/franko.desktop
#   share/icons/hicolor/<Größe>/apps/franko.png, …/scalable/apps/franko.svg
#   share/metainfo/org.franko_mail.Franko.metainfo.xml
#
# Das tar.gz legt LICENSE, README.md und THIRD-PARTY-LICENSES.html oben dazu, die AppImage
# nach usr/share/doc/franko. Nur deb und rpm enthalten share/franko/package-format.
#
# Werkzeuge (nur zum Bauen, nicht Teil von Franko):
#   appimagetool 1.9.1 – MIT, https://github.com/AppImage/appimagetool
#   nFPM 2.44.1 – MIT, https://github.com/goreleaser/nfpm
#   type2-runtime 20251108 – MIT; der ausführbare Kopf jeder AppImage. Achtung: Er ist laut
#     Projekt statisch mit libfuse 3 (LGPL-2.1) und squashfuse (BSD-2-Clause) gebaut. Die
#     AppImage liefert diesen Kopf mit aus, Franko selbst linkt nichts davon (ADR 0019).

set -euo pipefail

binary=$1 arch=$2 licenses=$3 out=$4
: "${VERSION:?VERSION fehlt (z. B. 1.0.0)}"
bin=franko

case $arch in
    x86_64 | aarch64) ;;
    *)
        echo "unbekannte Architektur: $arch" >&2
        exit 2
        ;;
esac

# nFPM, appimagetool und Laufzeit in festen Versionen, geprüft gegen die SHA-256 der Release-Dateien.
appimagetool_url=https://github.com/AppImage/appimagetool/releases/download/1.9.1
runtime_url=https://github.com/AppImage/type2-runtime/releases/download/20251108
nfpm_url=https://github.com/goreleaser/nfpm/releases/download/v2.44.1
declare -A sha256=(
    [nfpm_2.44.1_Linux_x86_64.tar.gz]=c9dbdb62bece673053f8a5a002fc26e392b16f239ee23970a0dba506d967dbbd
    [nfpm_2.44.1_Linux_arm64.tar.gz]=2264e8d533184df26f4b94fd0ee538b860ff9c1b0d0ff592acd7191f2b677e46
    [appimagetool-x86_64.AppImage]=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
    [appimagetool-aarch64.AppImage]=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
    [runtime-x86_64]=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
    [runtime-aarch64]=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
)

# Lädt eine Datei einmal in den Werkzeug-Cache und prüft ihre Summe bei jedem Aufruf.
fetch() {
    local url=$1 name=$2
    local file="$tools/$name"
    if [ ! -f "$file" ]; then
        curl --fail --location --silent --show-error --output "$file.part" "$url/$name"
        mv "$file.part" "$file"
    fi
    if ! echo "${sha256[$name]}  $file" | sha256sum --check --status; then
        echo "$name: Prüfsumme falsch, gelöscht; noch einmal starten" >&2
        rm -f "$file"
        exit 1
    fi
    echo "$file"
}

# Der oben beschriebene Baum unter einem Präfix.
prefix_tree() {
    local prefix=$1
    install -Dm755 "$binary" "$prefix/bin/$bin"
    install -Dm644 packaging/linux/franko.desktop "$prefix/share/applications/franko.desktop"
    install -Dm644 packaging/linux/org.franko_mail.Franko.metainfo.xml \
        "$prefix/share/metainfo/org.franko_mail.Franko.metainfo.xml"
    local icon
    for icon in packaging/icons/hicolor/*/apps/franko.*; do
        install -Dm644 "$icon" "$prefix/share/icons/${icon#packaging/icons/}"
    done
}

name="$bin-$VERSION-linux-$arch"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tools="${XDG_CACHE_HOME:-$HOME/.cache}/franko-packaging"
mkdir -p "$out" "$tools"
out=$(cd "$out" && pwd)
# Zeiten im Archiv aus dem Commit: derselbe Commit ergibt dasselbe Archiv.
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}

# Portables tar.gz.
root="$work/$name"
prefix_tree "$root"
install -m644 LICENSE README.md "$root/"
install -m644 "$licenses" "$root/THIRD-PARTY-LICENSES.html"
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$SOURCE_DATE_EPOCH" \
    -C "$work" -cf - "$name" | gzip -n -9 > "$out/$name.tar.gz"

# deb und rpm aus demselben Baum. nFPM heißt nach dem Rechner, auf dem gebaut wird, das Paket
# nach der Zielarchitektur; für rpm übersetzt nFPM selbst (amd64 → x86_64).
case $(uname -m) in
    aarch64) nfpm_host=arm64 ;;
    *) nfpm_host=x86_64 ;;
esac
case $arch in
    aarch64) export NFPM_ARCH=arm64 ;;
    *) export NFPM_ARCH=amd64 ;;
esac
nfpm_archive=$(fetch "$nfpm_url" "nfpm_2.44.1_Linux_$nfpm_host.tar.gz")
tar -xzf "$nfpm_archive" -C "$work" nfpm
mkdir "$work/formats"
export TREE=$root FORMATS=$work/formats VERSION
for format in deb rpm; do
    echo "$format" > "$FORMATS/$format"
    "$work/nfpm" package -f packaging/linux/nfpm.yaml -p "$format" -t "$out/"
done

if [ "${FRANKO_SKIP_APPIMAGE:-}" = 1 ]; then
    ls -l "$out"
    exit 0
fi

# AppImage. AppRun ist ein Link auf das Programm.
appdir="$work/AppDir"
prefix_tree "$appdir/usr"
install -Dm644 LICENSE "$appdir/usr/share/doc/$bin/LICENSE"
install -Dm644 "$licenses" "$appdir/usr/share/doc/$bin/THIRD-PARTY-LICENSES.html"
ln -s "usr/bin/$bin" "$appdir/AppRun"
cp packaging/linux/franko.desktop "$appdir/"
cp packaging/icons/hicolor/256x256/apps/franko.png "$appdir/"
ln -s franko.png "$appdir/.DirIcon"

appimagetool=$(fetch "$appimagetool_url" "appimagetool-$(uname -m).AppImage")
runtime=$(fetch "$runtime_url" "runtime-$arch")
chmod +x "$appimagetool"
# Ohne FUSE (Container, CI) entpackt sich das Werkzeug selbst, statt sich einzuhängen.
# --no-appstream: Die Metainfo heißt nach der AppStream-Kennung, nicht nach dem Starter;
# geprüft wird sie mit appstreamcli im Job „prepare“ von release.yml.
(
    cd "$work"
    ARCH=$arch APPIMAGE_EXTRACT_AND_RUN=1 "$appimagetool" --no-appstream \
        --runtime-file "$runtime" "$appdir" "$out/$name.AppImage"
)

ls -l "$out"
