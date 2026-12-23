#!/usr/bin/env bash
# Sets the app version, commits, tags v<version> and pushes; the Release workflow builds the installers.
# Usage: scripts/release.sh 1.2.0
set -euo pipefail

cd "$(dirname "$0")/.."
CONFIG=app/src-tauri/tauri.conf.json
MANIFEST=app/src-tauri/Cargo.toml

fail() {
  echo "release: $1" >&2
  exit 1
}

NEW=${1:-}
[[ $NEW =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "give the new version as X.Y.Z, e.g. scripts/release.sh 1.2.0"
TAG="v$NEW"

CURRENT=$(sed -n 's/^  "version": "\(.*\)",$/\1/p' "$CONFIG")
[[ -n $CURRENT ]] || fail "no version found in $CONFIG"
HIGHEST=$(printf '%s\n%s\n' "$CURRENT" "$NEW" | sort -t. -k1,1n -k2,2n -k3,3n | tail -1)
[[ $NEW != "$CURRENT" && $HIGHEST == "$NEW" ]] || fail "$NEW must be greater than the current version $CURRENT"

[[ -z $(git status --porcelain) ]] || fail "commit or stash your changes first, so the release is exactly what is on GitHub"
git rev-parse -q --verify "refs/tags/$TAG" >/dev/null && fail "tag $TAG already exists"
[[ -z $(git ls-remote --tags origin "$TAG") ]] || fail "tag $TAG already exists on origin"

perl -pi -e 's/^  "version": "[^"]*",$/  "version": "'"$NEW"'",/' "$CONFIG"
perl -0pi -e 's/^version = "[^"]*"/version = "'"$NEW"'"/m' "$MANIFEST"
cargo update --workspace --quiet

git add "$CONFIG" "$MANIFEST" Cargo.lock
git commit --quiet -m "Release $TAG"
git tag "$TAG"
git push --atomic origin HEAD "$TAG"

echo "Pushed $TAG ($CURRENT → $NEW). Check the Release workflow in the Actions tab, then publish the draft."
