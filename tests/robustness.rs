//! Damaged input must give an error, never a panic (design.md D7).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use rpt_save_spike::rpt_file::RptFile;
use rpt_save_spike::save::{StreamReplacement, replace_streams};
use rpt_save_spike::{edit, inspect, verify};

const FIXTURES: [&str; 4] =
    ["02_product_catalog.rpt", "22_shared_variables.rpt", "SportsTeams.rpt", "Top5USAsubCanada.rpt"];

fn fixture_bytes(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/public").join(name);
    std::fs::read(&path).unwrap_or_else(|_| panic!("missing {}: run scripts/fetch-fixtures.sh", path.display()))
}

/// Runs everything the CLI would run on these bytes; errors are fine, panics are not.
fn exercise(bytes: Vec<u8>) {
    let Ok(file) = RptFile::from_bytes(bytes) else { return };
    let _ = inspect::render(&file, true);
    let Ok(planned) = edit::roundtrip(&file) else { return };
    let Ok(new_bytes) = replace_streams(&file.bytes, &planned.replacements) else { return };
    if let Ok(after) = RptFile::from_bytes(new_bytes) {
        let _ = verify::compare(&file, &after);
    }
}

fn panics(bytes: Vec<u8>) -> bool {
    catch_unwind(AssertUnwindSafe(|| exercise(bytes))).is_err()
}

#[test]
fn truncated_files_do_not_panic() {
    let mut failures = Vec::new();
    for name in FIXTURES {
        let bytes = fixture_bytes(name);
        for step in 0..200 {
            let cut = bytes.len() * step / 200;
            if panics(bytes[..cut].to_vec()) {
                failures.push(format!("{name} cut at {cut}"));
            }
        }
    }
    assert!(failures.is_empty(), "panicked: {failures:?}");
}

#[test]
fn corrupted_contents_streams_do_not_panic() {
    let mut failures = Vec::new();
    for name in FIXTURES {
        let original = fixture_bytes(name);
        let file = RptFile::from_bytes(original.clone()).unwrap();
        for part in &file.parts {
            let stream = file.stream_bytes(&part.stream_path).unwrap();
            for step in 0..25 {
                let position = stream.len() * step / 25;
                let mut damaged = stream.clone();
                damaged[position] ^= 0xA5;
                let replacement = StreamReplacement { stream_path: part.stream_path.clone(), bytes: damaged };
                let bytes = replace_streams(&original, &[replacement]).unwrap();
                if panics(bytes) {
                    failures.push(format!("{name} {} byte {position}", part.stream_path));
                }
            }
        }
    }
    assert!(failures.is_empty(), "panicked: {failures:?}");
}
