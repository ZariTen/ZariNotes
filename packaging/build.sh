#!/usr/bin/env bash
set -euo pipefail

format=${1:?usage: build.sh deb-or-rpm OUTPUT_DIRECTORY}
out=${2:?supply an output directory}
case "$format" in deb|rpm) ;; *) exit 2 ;; esac
test "$(uname -m)" = x86_64
mkdir -p "$out"
out=$(realpath "$out")
cd "$(dirname "$0")/.."

# Build inside the target distribution, not against the build host's libc.
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
version=$(cargo metadata --locked --no-deps --format-version 1 | jq -er '.packages[] | select(.name == "zarinotes") | .version')
if [[ ! $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo 'Expected a numeric Cargo version (X.Y.Z).' >&2
    exit 1
fi
if [[ ${GITHUB_REF_TYPE:-} == tag && ${GITHUB_REF_NAME:-} != "v$version" ]]; then
    echo "Release tag must match Cargo.toml (v$version)." >&2
    exit 1
fi
cargo build --release --locked
target=$(cargo metadata --locked --no-deps --format-version 1 | jq -er .target_directory)
root=$work/root
install -Dm755 "$target/release/zarinotes" "$root/usr/bin/zarinotes"
SKIP_BUILD=1 SKIP_CACHE_UPDATE=1 PREFIX="$root/usr" ./install.sh
desktop-file-validate "$root/usr/share/applications/zarinotes.desktop"

case "$format" in
    deb)
        install -Dm644 LICENSE "$root/usr/share/doc/zarinotes/copyright"
        mkdir -p "$root/DEBIAN"
        printf 'Package: zarinotes\nVersion: %s-1\n' "$version" > "$root/DEBIAN/control"
        cat >> "$root/DEBIAN/control" <<'EOF'
Section: editors
Priority: optional
Architecture: amd64
Maintainer: ZariTen <48529745+ZariTen@users.noreply.github.com>
Depends: libc6 (>= 2.41), libgcc-s1, libfontconfig1, libfreetype6, libgl1, libegl1, libvulkan1, libwayland-client0, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libxcursor1, libxrandr2, libxi6, libxinerama1, libxcb1, libxext6
Recommends: xdg-desktop-portal, wl-clipboard, xclip
Homepage: https://github.com/ZariTen/ZariNotes
Description: Offline Markdown writer
 Edit Markdown notes stored in a local folder.
EOF
        package="$out/zarinotes_${version}-1_amd64.deb"
        dpkg-deb --root-owner-group --build "$root" "$package"
        ;;
    rpm)
        install -Dm644 LICENSE "$root/usr/share/licenses/zarinotes/LICENSE"
        mkdir -p "$work/rpm"
        rpmbuild -bb --define "_topdir $work/rpm" --define "zarinotes_root $root" \
            --define "zarinotes_version $version" packaging/zarinotes.spec
        files=("$work"/rpm/RPMS/x86_64/zarinotes-*.rpm)
        test "${#files[@]}" = 1
        package="$out/${files[0]##*/}"
        install -m644 "${files[0]}" "$package"
        ;;
esac
bash packaging/check-package.sh "$package"