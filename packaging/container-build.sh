#!/usr/bin/env bash
set -euo pipefail

case ${1:-} in
    deb)
        apt-get update
        apt-get install -y --no-install-recommends jq desktop-file-utils pkg-config \
            libfontconfig-dev libfreetype-dev libwayland-dev libxkbcommon-dev \
            libxkbcommon-x11-dev libxcb1-dev
        ;;
    rpm)
        dnf install -y cargo gcc pkgconf-pkg-config jq rpm-build desktop-file-utils \
            fontconfig-devel freetype-devel wayland-devel libxkbcommon-devel \
            libxkbcommon-x11-devel libxcb-devel
        ;;
    *) exit 2 ;;
esac
exec bash packaging/build.sh "$1" "$2"