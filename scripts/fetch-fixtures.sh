#!/usr/bin/env bash
# Downloads public rpt-rs test reports (pinned commit) into tests/fixtures/public/.
set -euo pipefail

REV=3f5beb51dd34d36c4a4326280d25f473b44889d1
BASE="https://raw.githubusercontent.com/MrSrsen/rpt-rs/$REV"
DEST="$(cd "$(dirname "$0")/.." && pwd)/tests/fixtures/public"

# sha256  upstream-path
FIXTURES="
095bc2b6e44473243bbe32a021e63f88b99ac04a25a78031e5c1ea6f0530c200 tests/meridian/reports/probes/22_shared_variables.rpt
840329b8b059b79ae160a0b757f2637a33852c0014ae462119103d89e7f301fd tests/meridian/reports/sales/02_product_catalog.rpt
b0215282b6941a27698c138e20da8573dd7b90e2a3087b53a35ab739cb923cf4 tests/fixtures/reports/benbrahim777/Top5USAsubCanada.rpt
cba095e15002fdd2d4a5a573a9ec3eed3e4e5ac62eff616ce946ac3f01999edc tests/fixtures/reports/worrall/SportsTeams.rpt
"

mkdir -p "$DEST"
echo "$FIXTURES" | while read -r sha path; do
  [ -z "$path" ] && continue
  out="$DEST/$(basename "$path")"
  curl -fsSL "$BASE/$path" -o "$out.part"
  echo "$sha  $out.part" | shasum -a 256 -c --quiet
  mv "$out.part" "$out"
  echo "fetched $(basename "$path")"
done
