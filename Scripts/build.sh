#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
swift build -c release
bin="$(swift build -c release --show-bin-path)"
mkdir -p "$PWD/dist"
app="$PWD/dist/VocalFlow.app"
if [[ "${1:-}" == "--archive" ]]; then
    stage="$(mktemp -d "$PWD/.build/package.XXXXXX")"
    trap 'rm -rf -- "$stage"' EXIT
    app="$stage/VocalFlow.app"
fi
icons="$PWD/.build/VocalFlow.iconset"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$icons"
swift Scripts/Icon.swift "$icons"
iconutil -c icns "$icons" -o "$app/Contents/Resources/VocalFlow.icns"
cp Info.plist "$app/Contents/"
cp "$bin/VocalFlow" "$app/Contents/MacOS/"
codesign --force --sign "${SIGN_IDENTITY:--}" "$app"
codesign --verify --strict "$app"
if [[ "${1:-}" == "--archive" ]]; then
    version="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' Info.plist)"
    zip="$PWD/dist/VocalFlow-$version.zip"
    ditto -c -k --keepParent "$app" "$zip"
    echo "$zip"
else
    echo "$app"
fi
