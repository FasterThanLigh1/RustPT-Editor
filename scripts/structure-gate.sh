#!/usr/bin/env bash
# Writes the five rpt-add-objects-spike outputs from the public 02_product_catalog.rpt, plus the
# checklist for opening them in Crystal Reports. Each output starts from the original file.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
INPUT="$ROOT/tests/fixtures/public/02_product_catalog.rpt"
OUT="$ROOT/out/structure"
[ -f "$INPUT" ] || { echo "missing $INPUT: run scripts/fetch-fixtures.sh" >&2; exit 1; }

cargo build -q --manifest-path "$ROOT/Cargo.toml" --bin rpt
RPT="$ROOT/target/debug/rpt"
mkdir -p "$OUT"

"$RPT" duplicate "$INPUT" "$OUT/01-duplicate.rpt" --force --report main --object Text3 --left 1200 --top 360
"$RPT" add-text "$INPUT" "$OUT/02-add-text.rpt" --force --report main --section Section1 \
  --left 5880 --top 600 --width 2880 --height 240 --text "Tổng cộng"
"$RPT" add-field "$INPUT" "$OUT/03-add-field.rpt" --force --report main --section GroupHeaderSection3 \
  --field product.sku --left 3000 --top 0 --width 1500 --height 240
"$RPT" delete "$INPUT" "$OUT/04-delete.rpt" --force --report main --object Text4
"$RPT" add-section "$INPUT" "$OUT/05-add-section.rpt" --force --report main --after Section3 --height 300

cat > "$OUT/CHECKLIST.md" <<'EOF'
# Crystal Reports gate: rpt-add-objects-spike

Open the files in order and stop at the first failure. For each step, record pass, fail or not tested, and what Crystal Reports showed. Every file starts from the original `02_product_catalog.rpt`.

For every file:
- It opens without an error or a repair prompt.
- Design view shows the change below and nothing else.
- Preview runs with the saved data.
- Save it in Crystal Reports under a new name, close it, and open that copy again.

| Step | File | What to look for | Result |
|---|---|---|---|
| 1 | `01-duplicate.rpt` | Report header: a second "MERIDIAN GLOBAL LOGISTICS" named `Text11`, directly under the first (left 1200, top 360), same font and size. The original `Text3` is unchanged. Move and edit the copy: the original does not change. | |
| 2 | `02-add-text.rpt` | Report header, right of the address line: a text object `Text11` reading "Tổng cộng" (Vietnamese diacritics intact), in the 8 pt font of the page footer note. | |
| 3 | `03-add-field.rpt` | Group header #3: a field `sku2` at left 3000, bound to `{product.sku}` with the formatting of `name1` (the template). Preview shows a SKU in each group header #3. | |
| 4 | `04-delete.rpt` | Report header: the address line `Text4` is gone. Everything else is where it was. | |
| 5 | `05-add-section.rpt` | Details now has two sections, "Details a" (the products) and an empty "Details b" named `Section6`, 300 twips high. Section Expert lists both. Box1 still spans the product row only, and Line3 is still in the page footer. Preview prints an empty band after each product row. | |
EOF

echo "wrote $OUT (5 reports and CHECKLIST.md)"
