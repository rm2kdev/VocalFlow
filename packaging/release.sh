#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ $1 == check ]]; then
    version=$(python3 - <<'PY'
import plistlib, tomllib
with open("Cargo.toml", "rb") as f:
    version = tomllib.load(f)["package"]["version"]
with open("packaging/macos/Info.plist", "rb") as f:
    if plistlib.load(f)["CFBundleShortVersionString"] != version:
        raise SystemExit("macOS and Cargo versions must match")
print(version)
PY
    )
    if [[ ! $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
        echo "Skipping non-stable version $version"
        exit 0
    fi
    tag=v$version
    releases=$(gh api --paginate "repos/$GITHUB_REPOSITORY/releases" --jq '.[] | select(.draft == false) | .tag_name')
    if grep -Fxq "$tag" <<< "$releases"; then
        echo "$tag is already published."
        exit 0
    fi
    head=$(gh api "repos/$GITHUB_REPOSITORY/commits/main" --jq .sha)
    if [[ $GITHUB_SHA != "$head" ]]; then
        echo "A newer main build supersedes this run."
        exit 0
    fi
    echo "tag=$tag" >> "$GITHUB_OUTPUT"
    exit 0
fi

[[ $1 == publish && $RELEASE_TAG =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]
cd dist
files=(VocalFlow-macOS-universal.zip VocalFlow-Windows-x64.exe VocalFlow-Linux-x64.deb VocalFlow-Linux-x64.tar.gz)
for file in "${files[@]}"; do
    test -s "$file" || { echo "Missing $file" >&2; exit 1; }
done
sha256sum "${files[@]}" > SHA256SUMS.txt
# Never attach new binaries to a tag that points at a different revision.
ref=$(gh api "repos/$GITHUB_REPOSITORY/git/matching-refs/tags/$RELEASE_TAG" \
    --jq ".[] | select(.ref == \"refs/tags/$RELEASE_TAG\") | .object.sha")
if [[ -n $ref && $ref != "$GITHUB_SHA" ]]; then
    echo "Refusing to reuse an existing tag for a different commit." >&2
    exit 1
fi
gh release create "$RELEASE_TAG" --repo "$GITHUB_REPOSITORY" --target "$GITHUB_SHA" \
    --title "VocalFlow $RELEASE_TAG" --notes-file ../packaging/release.md \
    "${files[@]}" SHA256SUMS.txt
