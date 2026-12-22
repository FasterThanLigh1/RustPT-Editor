# Vendored rpt-reader

A copy of `crates/rpt-reader` from https://github.com/MrSrsen/rpt-rs at commit
`3f5beb51dd34d36c4a4326280d25f473b44889d1`, under its MPL-2.0 licence (`LICENSE`).
The root `Cargo.toml` points every `rpt-reader` dependency here with `[patch]`.

## Changes

1. `src/io/edit.rs`: `Rpt::reencode_contents` is `pub` instead of private.

   ```diff
   -    fn reencode_contents(&self, new_logical: &[u8]) -> Result<Vec<u8>> {
   +    pub fn reencode_contents(&self, new_logical: &[u8]) -> Result<Vec<u8>> {
   ```

   Why: adding or deleting objects and sections inserts or removes whole top-level records, so the
   whole `Contents` stream has to be deflated and encrypted again from new logical bytes. The
   public edit methods only change bytes inside one existing record.

2. `Cargo.toml`: the workspace-inherited fields and dependencies are written out with the same
   versions; `rpt-model` comes from git at the same commit. The upstream `tests/` and
   dev-dependencies are not copied.

Nothing else differs; check with
`diff -r <cargo git checkout>/crates/rpt-reader/src vendor/rpt-reader/src`.

To drop the copy once upstream exposes the method: delete this folder and the `[patch]` section.
