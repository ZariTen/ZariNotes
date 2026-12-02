#!/usr/bin/env bash
set -euo pipefail

package=${1:?usage: check-package.sh PACKAGE}
test -f "$package"

case "$package" in
    *.deb)
        test "$(dpkg-deb -f "$package" Package)" = zarinotes
        test "$(dpkg-deb -f "$package" Architecture)" = amd64
        files=$(dpkg-deb -c "$package" | awk '{print $NF}' | sed 's#^\./#/#')
        ;;
    *.rpm)
        test "$(rpm -qp --qf '%{NAME} %{ARCH}' "$package")" = 'zarinotes x86_64'
        files=$(rpm -qlp "$package")
        ;;
    *) exit 2 ;;
esac

for path in /usr/bin/zarinotes /usr/share/applications/zarinotes.desktop /usr/share/icons/hicolor/scalable/apps/zarinotes.svg; do
    grep -Fx "$path" <<< "$files"
done