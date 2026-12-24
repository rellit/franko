#!/usr/bin/env bash
# Baut aus dem fertigen Linux-tar.gz von package.sh ein Flatpak-Bündel (ADR 0026).
#
#   packaging/linux/flatpak.sh TARBALL ARCH OUT
#
#   TARBALL  franko-VERSION-linux-ARCH.tar.gz
#   ARCH     x86_64 oder aarch64
#   OUT      Zielordner; Ergebnis: OUT/franko-VERSION-linux-ARCH.flatpak
#
# Das Bündel ist unsigniert, signiert wird im Paket-Repository (rellit/packages). Ein SDK ist
# nicht nötig: Franko ist schon gebaut, hier kommen nur Dateien und Rechte zusammen.
# Braucht flatpak ab 1.12 (LGPL-2.1, nur zum Bauen, nicht Teil von Franko).
set -euo pipefail

tarball=$(realpath "$1") arch=$2 out=$3
id=org.franko_mail.Franko # wie desktop::FLATPAK_ID im Programm
runtime=26.08
name=$(basename "$tarball" .tar.gz)
mkdir -p "$out"
out=$(realpath "$out")

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tar -xzf "$tarball" -C "$work"
tree="$work/$name"
app="$work/app"
share="$app/files/share"

install -Dm755 "$tree/bin/franko" "$app/files/bin/franko"
mkdir -p "$app/var/tmp" "$app/var/run"

# Flatpak gibt nur Dateien nach außen, die wie die App heißen.
install -Dm644 "$tree/share/applications/franko.desktop" "$share/applications/$id.desktop"
sed -i "s/^Icon=.*/Icon=$id/; s/^StartupWMClass=.*/StartupWMClass=$id/" "$share/applications/$id.desktop"
(cd "$tree/share/icons" && find . -name 'franko.*' -type f) | while read -r icon; do
    install -Dm644 "$tree/share/icons/$icon" "$share/icons/$(dirname "$icon")/$id.${icon##*.}"
done
install -Dm644 "$tree/share/metainfo/$id.metainfo.xml" "$share/metainfo/$id.metainfo.xml"
sed -i "s|>franko.desktop</launchable>|>$id.desktop</launchable>|" "$share/metainfo/$id.metainfo.xml"
grep -q "$id.desktop</launchable>" "$share/metainfo/$id.metainfo.xml"
install -Dm644 -t "$share/licenses/$id" "$tree/LICENSE" "$tree/THIRD-PARTY-LICENSES.html"

# Statt „flatpak build-init“, das dafür das SDK (über 600 MB) verlangt.
cat >"$app/metadata" <<EOF
[Application]
name=$id
runtime=org.freedesktop.Platform/$arch/$runtime
sdk=org.freedesktop.Sdk/$arch/$runtime
EOF

# Rechte: so wenig wie möglich, vor allem kein Zugriff auf Dateien. Dateidialoge, Browser und
# Anhänge laufen über die Portale, die jede App ohne eigenes Recht benutzen darf.
rights=(
    --share=network          # Mailserver
    --share=ipc              # gemeinsamer Speicher unter X11
    --socket=wayland
    --socket=fallback-x11    # X11 nur ohne Wayland
    --device=dri             # Grafikkarte
    --talk-name=org.freedesktop.secrets          # Passwörter im Schlüsselbund
    --talk-name=org.freedesktop.Notifications    # Klick auf die Meldung öffnet die Mail
    --talk-name=org.kde.StatusNotifierWatcher    # Symbol im Infobereich
)
flatpak build-finish "$app" --command=franko "${rights[@]}"
flatpak build-export --arch="$arch" "$work/repo" "$app" stable
flatpak build-bundle --arch="$arch" \
    --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
    "$work/repo" "$out/$name.flatpak" "$id" stable
ls -l "$out/$name.flatpak"
