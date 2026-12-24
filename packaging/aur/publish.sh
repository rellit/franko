#!/usr/bin/env bash
# Veröffentlicht ein AUR-Paket von Franko für eine erschienene Version: nimmt das PKGBUILD aus
# packaging/aur/PAKET, setzt pkgver, pkgrel und die Prüfsummen, baut das Paket zur Probe,
# schreibt .SRCINFO und pusht beides ins AUR. Ein Paket, das es im AUR noch nicht gibt, legt
# der Push an. .github/workflows/publish.yml ruft es nach jedem Release in einem
# Arch-Linux-Container auf; die Einrichtung steht in docs/plan/RELEASE.md. Übernommen von Strax
# (gleicher Maintainer, MIT).
#
# Aufruf: packaging/aur/publish.sh PAKET VERSION [--dry-run]
#
#   PAKET      franko-bin oder franko
#   VERSION    die erschienene Version ohne „v“, z. B. 1.0.0
#   --dry-run  alles außer dem Push
#
#   AUR_SSH_PRIVATE_KEY  privater Schlüssel des AUR-Kontos (nicht für --dry-run)
#   AUR_USERNAME         Autor des AUR-Commits (optional; dieselben Secrets
#   AUR_EMAIL            wie bei Strax und mdnotes)
#
# Als root gestartet (im Container) installiert es die Werkzeuge, legt einen Bau-Benutzer an
# und startet sich als dieser neu: makepkg verweigert root.

set -euo pipefail

# Host-Schlüssel des AUR; Fingerabdruck SHA256:RFzBCUItH9LZS0cKB5UE6ceAYhBD5C8GeOBip8Z11+4
# wie auf https://aur.archlinux.org veröffentlicht.
aur_host_key='aur.archlinux.org ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIEuBKrPzbawxA/k2g6NcyV5jmqwJ2s+zpgZGZ7tpLIcN'

if [ "$(id -u)" = 0 ]; then
    pacman -Syu --noconfirm --needed base-devel git namcap openssh pacman-contrib sudo
    id builder > /dev/null 2>&1 || useradd --create-home builder
    echo 'builder ALL=(ALL) NOPASSWD: /usr/bin/pacman' > /etc/sudoers.d/builder
    exec sudo --user=builder \
        --preserve-env=AUR_SSH_PRIVATE_KEY,AUR_USERNAME,AUR_EMAIL \
        "$0" "$@"
fi

package=${1:?Aufruf: publish.sh PAKET VERSION [--dry-run]}
version=${2:?Aufruf: publish.sh PAKET VERSION [--dry-run]}
dry_run=false
[ "${3:-}" = --dry-run ] && dry_run=true

here=$(cd "$(dirname "$0")" && pwd)
if [ ! -f "$here/$package/PKGBUILD" ]; then
    echo "kein PKGBUILD in $here/$package" >&2
    exit 2
fi
# pkgver erlaubt keinen Bindestrich; Vorabversionen gehen nicht ins AUR.
if ! [[ "$version" =~ ^[0-9]+(\.[0-9]+)*$ ]]; then
    echo "keine Release-Version: $version" >&2
    exit 2
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Das Paket, wie es das AUR hat; ein leeres Repository für ein neues Paket.
git clone --quiet "https://aur.archlinux.org/$package.git" "$work/aur"
aur_version='' aur_release=0
if [ -f "$work/aur/.SRCINFO" ]; then
    aur_version=$(sed -n 's/^\tpkgver = //p' "$work/aur/.SRCINFO")
    aur_release=$(sed -n 's/^\tpkgrel = //p' "$work/aur/.SRCINFO")
fi

set_field() { sed -i "s/^$1=.*/$1=$2/" PKGBUILD; }

mkdir "$work/build"
cp "$here/$package/PKGBUILD" "$work/build/"
cd "$work/build"
set_field pkgver "$version"
set_field pkgrel 1
if [ "$aur_version" = "$version" ]; then
    set_field pkgrel "$aur_release"
fi
# Lädt die Dateien des Releases für alle Architekturen und trägt ihre SHA-256 ein.
updpkgsums
# Ein geändertes PKGBUILD für die Version, die das AUR schon hat, bekommt ein neues pkgrel.
if [ "$aur_version" = "$version" ] && ! cmp -s PKGBUILD "$work/aur/PKGBUILD"; then
    set_field pkgrel $((aur_release + 1))
fi

makepkg --syncdeps --noconfirm --cleanbuild
makepkg --printsrcinfo > .SRCINFO
if command -v namcap > /dev/null; then
    namcap PKGBUILD ./*.pkg.tar.*
else
    echo "namcap fehlt, Prüfung übersprungen (im Container installiert das Skript es selbst)."
fi

if cmp -s PKGBUILD "$work/aur/PKGBUILD"; then
    echo "Das AUR hat dieses PKGBUILD von $package schon; nichts zu pushen."
    exit 0
fi

cp PKGBUILD .SRCINFO "$work/aur/"
cd "$work/aur"
git add PKGBUILD .SRCINFO
release=$(sed -n 's/^pkgrel=//p' PKGBUILD)
git -c user.name="${AUR_USERNAME:-github-actions[bot]}" \
    -c user.email="${AUR_EMAIL:-41898282+github-actions[bot]@users.noreply.github.com}" \
    commit --quiet --message "Update to $version-$release"
git show --stat HEAD

if $dry_run; then
    echo "Probelauf: nicht gepusht."
    exit 0
fi

: "${AUR_SSH_PRIVATE_KEY:?das Secret AUR_SSH_PRIVATE_KEY ist nicht gesetzt}"
mkdir -m 700 "$work/ssh"
printf '%s\n' "$AUR_SSH_PRIVATE_KEY" > "$work/ssh/key"
chmod 600 "$work/ssh/key"
echo "$aur_host_key" > "$work/ssh/known_hosts"
export GIT_SSH_COMMAND="ssh -i $work/ssh/key -o IdentitiesOnly=yes -o UserKnownHostsFile=$work/ssh/known_hosts -o StrictHostKeyChecking=yes"
git push "ssh://aur@aur.archlinux.org/$package.git" HEAD:master
echo "$package $version-$release im AUR veröffentlicht."
