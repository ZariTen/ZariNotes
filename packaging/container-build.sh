#!/usr/bin/env bash
set -euo pipefail

case ${1:-} in
    deb)
        apt-get update
        apt-get install -y --no-install-recommends jq desktop-file-utils
        ;;
    rpm)
        dnf install -y cargo gcc pkgconf-pkg-config jq rpm-build desktop-file-utils
        ;;
    *) exit 2 ;;
esac
exec bash packaging/build.sh "$1" "$2"