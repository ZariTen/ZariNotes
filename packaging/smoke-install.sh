#!/usr/bin/env bash
set -euo pipefail

package=${1:?usage: smoke-install.sh PACKAGE}
case "$package" in
    *.deb)
        apt-get update
        apt-get install -y --no-install-recommends "$package"
        test "$(dpkg-query -W -f='${db:Status-Abbrev}' zarinotes)" = 'ii '
        ;;
    *.rpm)
        dnf install -y --setopt=install_weak_deps=False "$package"
        rpm -q zarinotes
        ;;
    *) exit 2 ;;
esac

[[ -x /usr/bin/zarinotes && -f /usr/share/applications/zarinotes.desktop \
    && -f /usr/share/icons/hicolor/scalable/apps/zarinotes.svg ]]
linked=$(ldd /usr/bin/zarinotes)
if grep -F 'not found' <<< "$linked"; then exit 1; fi
printf '%s\n' "$linked"