#!/usr/bin/env bash
# Prüft deb und rpm aus package.sh: lintian, dann Installation, Start mit --version und Entfernen
# in Containern der unterstützten Distributionen (parallel).
#
#   packaging/linux/test-packages.sh DIST      (braucht docker, lintian, rpm)
#
# Nur die Pakete der Architektur dieses Rechners; Oberfläche und Menüs prüft die Checkliste
# docs/plan/checklisten/installation-m15.md.
set -euo pipefail

dist=$(realpath "$1")
deb_arch=$(dpkg --print-architecture)
rpm_arch=$(uname -m)

lintian --fail-on error "$dist"/franko_*_"$deb_arch".deb
rpm -qp --requires "$dist"/franko-*."$rpm_arch".rpm

check='grep -qx "$format" /usr/share/franko/package-format; test -f /usr/share/applications/franko.desktop
    ! ldd /usr/bin/franko | grep "not found"; franko --version'
apt="set -e; format=deb; export DEBIAN_FRONTEND=noninteractive; apt-get update -qq
    apt-get install -y -qq --no-install-recommends /dist/franko_*_$deb_arch.deb >/dev/null; $check
    apt-get purge -y -qq franko >/dev/null; test ! -e /usr/bin/franko"
dnf="set -e; format=rpm; dnf -y -q install --setopt=install_weak_deps=False /dist/franko-*.$rpm_arch.rpm; $check
    dnf -y -q remove franko; test ! -e /usr/bin/franko"
zypper="set -e; format=rpm; zypper -q -n install --no-recommends --allow-unsigned-rpm /dist/franko-*.$rpm_arch.rpm; $check
    zypper -q -n remove franko; test ! -e /usr/bin/franko"

logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT
jobs=()
start() {
    docker run --rm -v "$dist:/dist:ro" "$1" bash -c "$2" >"$logs/${1//[:\/]/-}" 2>&1 &
    jobs+=("$!|$1")
}
for image in debian:12 ubuntu:22.04 ubuntu:24.04; do start "$image" "$apt"; done
start fedora:latest "$dnf"
start opensuse/tumbleweed "$zypper"

failed=0
for job in "${jobs[@]}"; do
    image=${job#*|}
    if wait "${job%%|*}"; then echo "== $image: ok"; else echo "::error::$image: Installation fehlgeschlagen"; failed=1; fi
    cat "$logs/${image//[:\/]/-}"
done
exit "$failed"
