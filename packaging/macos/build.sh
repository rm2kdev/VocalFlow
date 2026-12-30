#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
profile=release
if [ "${1:-}" = --debug ]; then
    profile=debug
    cargo build --locked
else
    cargo build --locked --release
fi
if [ "${1:-}" = --universal ]; then
    case "$(uname -m)" in
        x86_64) other=aarch64-apple-darwin ;;
        arm64) other=x86_64-apple-darwin ;;
        *) exit 1 ;;
    esac
    cargo build --release --locked --target "$other"
fi

# Keep developer signing opt-in and local. Never fall back to ad hoc when
# a configured identity is unavailable, as that invalidates privacy grants.
identity=${SIGN_IDENTITY:-}
if [ -z "$identity" ] && [ -f .macos-sign-identity ]; then
    identity=$(cat .macos-sign-identity)
    test -n "$identity" || { echo "Empty .macos-sign-identity" >&2; exit 1; }
fi
if [ -z "$identity" ]; then
    echo 'Ad hoc build. Privacy grants may need renewing after changes.' >&2
    identity=-
fi
mkdir -p dist
stage=$(mktemp -d "dist/.build.XXXXXXXX")
app="$stage/VocalFlow.app"
dest="dist/VocalFlow.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp packaging/macos/Info.plist "$app/Contents/"
cp packaging/macos/VocalFlow.icns "$app/Contents/Resources/"
binary="$app/Contents/MacOS/VocalFlow"
if [ "${1:-}" = --universal ]; then
    lipo -create "target/$profile/vocalflow" "target/$other/$profile/vocalflow" -output "$binary"
else
    cp "target/$profile/vocalflow" "$binary"
fi
codesign --force --timestamp=none --sign "$identity" "$app"
codesign --verify --strict "$app"

# Move the signed executable into place without modifying a running image.
mkdir -p "$dest/Contents/MacOS" "$dest/Contents/Resources"
mv "$app/Contents/Info.plist" "$dest/Contents/"
mv "$app/Contents/Resources/VocalFlow.icns" "$dest/Contents/Resources/"
mkdir -p "$dest/Contents/_CodeSignature"
mv "$app/Contents/_CodeSignature/CodeResources" "$dest/Contents/_CodeSignature/"
mv "$app/Contents/MacOS/VocalFlow" "$dest/Contents/MacOS/VocalFlow"
rmdir "$app/Contents/MacOS" "$app/Contents/Resources" "$app/Contents/_CodeSignature" "$app/Contents" "$app" "$stage"
codesign --verify --strict "$dest"
echo "$dest"
