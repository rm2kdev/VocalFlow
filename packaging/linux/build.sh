#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build --release --locked
mkdir -p dist
stage=$(mktemp -d)
root="$stage/package"
bin="$root/usr/bin/vocalflow"
install -Dm755 target/release/vocalflow "$bin"
install -Dm644 packaging/linux/dev.rm2k.VocalFlowRust.desktop -t "$root/usr/share/applications"
install -Dm644 LICENSE "$root/usr/share/doc/vocalflow/copyright"

# Derive the shared library requirements from the linked executable.
version=$("$bin" --version)
version=${version#VocalFlow }
mkdir -p "$stage/debian" "$root/DEBIAN"
cat > "$stage/debian/control" <<CONTROL
Source: vocalflow
Maintainer: VocalFlow <rm2kdev@users.noreply.github.com>

Package: vocalflow
Architecture: amd64
Description: Local dictation and project prompts
CONTROL
deps=$(cd "$stage" && dpkg-shlibdeps -O "$bin")
cat > "$root/DEBIAN/control" <<CONTROL
Package: vocalflow
Version: $version
Architecture: amd64
Maintainer: VocalFlow <rm2kdev@users.noreply.github.com>
Homepage: https://github.com/rm2kdev/VocalFlow
Depends: ${deps#shlibs:Depends=}, libvulkan1, libayatana-appindicator3-1
Description: Local dictation and project prompts
CONTROL

deb=dist/VocalFlow-Linux-x64.deb
dpkg-deb --build --root-owner-group "$root" "$deb"
sudo apt-get install -y "./$deb"
test "$(/usr/bin/vocalflow --version)" = "VocalFlow $version"
tar -czf dist/VocalFlow-Linux-x64.tar.gz -C "$root/usr/bin" vocalflow \
    -C "$root/usr/share/applications" dev.rm2k.VocalFlowRust.desktop -C "$PWD" LICENSE
tar -tzf dist/VocalFlow-Linux-x64.tar.gz
