//! `rpt scrub` against the public fixtures, plus one with author metadata written in by the test.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use rpt_save_spike::rpt_file::RptFile;
use rpt_save_spike::save::{StreamReplacement, replace_streams};

fn fixture(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/public").join(name);
    assert!(path.exists(), "missing {}: run scripts/fetch-fixtures.sh", path.display());
    path
}

fn rpt(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rpt")).args(args).output().expect("run rpt")
}

fn scratch_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rpt-scrub-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// An OLE `SummaryInformation` property set with a code page, an Author and a Last-Saved-By.
fn summary_information(author: &str, last_saved_by: &str) -> Vec<u8> {
    fn string_property(text: &str) -> Vec<u8> {
        let mut value = text.as_bytes().to_vec();
        value.push(0);
        let mut out = 0x1Eu32.to_le_bytes().to_vec();
        out.extend((value.len() as u32).to_le_bytes());
        out.extend(&value);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
        out
    }
    let mut code_page = 2u32.to_le_bytes().to_vec();
    code_page.extend(65001u16.to_le_bytes());
    code_page.extend([0, 0]);
    let properties = [(1u32, code_page), (4, string_property(author)), (8, string_property(last_saved_by))];

    let mut offsets: Vec<u8> = Vec::new();
    let mut values: Vec<u8> = Vec::new();
    let mut offset = 8 + 8 * properties.len();
    for (id, bytes) in &properties {
        offsets.extend(id.to_le_bytes());
        offsets.extend((offset as u32).to_le_bytes());
        offset += bytes.len();
        values.extend(bytes);
    }
    let mut section = (offset as u32).to_le_bytes().to_vec();
    section.extend((properties.len() as u32).to_le_bytes());
    section.extend(offsets);
    section.extend(values);

    let mut out = vec![0xFE, 0xFF, 0x00, 0x00, 0x0A, 0x00, 0x02, 0x00];
    out.extend([0u8; 16]);
    out.extend(1u32.to_le_bytes());
    out.extend([0xE0, 0x85, 0x9F, 0xF2, 0xF9, 0x4F, 0x68, 0x10, 0xAB, 0x91, 0x08, 0x00, 0x2B, 0x27, 0xB3, 0xD9]);
    out.extend(48u32.to_le_bytes());
    out.extend(section);
    out
}

#[test]
fn scrub_clears_author_and_last_saved_by() {
    let dir = scratch_dir("author");
    let original = std::fs::read(fixture("SportsTeams.rpt")).unwrap();
    let with_author = replace_streams(
        &original,
        &[StreamReplacement {
            stream_path: "\u{5}SummaryInformation".into(),
            bytes: summary_information("Test Author", "Someone Else"),
        }],
    )
    .unwrap();
    let input = dir.join("with_author.rpt");
    std::fs::write(&input, with_author).unwrap();
    let before = rpt_reader::Rpt::open(&input).unwrap();
    assert_eq!(before.report().summary_info.author, "Test Author", "test fixture setup");

    let output = dir.join("scrubbed.rpt");
    let run = rpt(&["scrub", input.to_str().unwrap(), output.to_str().unwrap()]);
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let after = rpt_reader::Rpt::open(&output).unwrap();
    assert_eq!(after.report().summary_info.author, "");
    assert_eq!(after.report().summary_info.last_saved_by, "");

    let verify = rpt(&["verify", input.to_str().unwrap(), output.to_str().unwrap()]);
    let report = String::from_utf8_lossy(&verify.stdout);
    assert_eq!(report.trim(), "stream SummaryInformation: changed\nno record changes", "{report}");
}

#[test]
fn scrub_keeps_cached_images_and_always_warns() {
    let dir = scratch_dir("images");
    for (name, expected_notes) in [
        ("02_product_catalog.rpt", vec!["1 zlibBLOB stream, NOT blanked", "1 Embedding storage", "1 SavedRecordsStream stream, NOT removed"]),
        ("22_shared_variables.rpt", Vec::<&str>::new()),
        ("Top5USAsubCanada.rpt", vec!["2 SavedRecordsStream streams, NOT removed"]),
    ] {
        let input = fixture(name);
        let output = dir.join(name);
        let run = rpt(&["scrub", input.to_str().unwrap(), output.to_str().unwrap()]);
        let warning = String::from_utf8_lossy(&run.stderr);
        assert!(run.status.success(), "{warning}");
        assert!(warning.contains("Check these by hand before sharing"), "{warning}");
        assert!(warning.contains("static text objects and formula bodies"), "{warning}");
        for note in expected_notes {
            assert!(warning.contains(note), "{name}: {warning}");
        }

        let before = RptFile::open(&input).unwrap();
        let after = RptFile::open(&output).unwrap();
        for path in before.stream_paths.iter().filter(|path| path.contains("zlibBLOB")) {
            assert_eq!(before.stream_bytes(path).unwrap(), after.stream_bytes(path).unwrap(), "{path}");
        }
        let verify = rpt(&["verify", input.to_str().unwrap(), output.to_str().unwrap()]);
        assert_eq!(verify.status.code(), Some(0), "{}", String::from_utf8_lossy(&verify.stdout));
    }
}

#[test]
fn scrub_shortens_reimport_paths_in_subreports() {
    use rpt_reader::fields::FieldEdit;
    use rpt_reader::raw::RecordTag;

    let dir = scratch_dir("reimport");
    let original = std::fs::read(fixture("22_shared_variables.rpt")).unwrap();
    let file = RptFile::from_bytes(original.clone()).unwrap();
    let sub = &file.parts[1];
    let long_path = r"C:\Users\someone\Reports\InvoiceAccSub.rpt".to_string();
    let patched = sub
        .rpt
        .patch_record_field(RecordTag(rpt_save_spike::scrub::REIMPORT_INFO), 0, "source_path", &FieldEdit::Text(long_path))
        .expect("set a re-import path for the test");
    let new_contents = rpt_save_spike::rpt_file::contents_of(&patched).unwrap();
    let with_path = replace_streams(
        &original,
        &[StreamReplacement { stream_path: sub.stream_path.clone(), bytes: new_contents }],
    )
    .unwrap();
    let input = dir.join("with_path.rpt");
    std::fs::write(&input, with_path).unwrap();

    let output = dir.join("scrubbed.rpt");
    let run = rpt(&["scrub", input.to_str().unwrap(), output.to_str().unwrap()]);
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let after = rpt_reader::Rpt::open(&output).unwrap();
    let reimport = after.report().subreports[0].report.reimport.as_ref().expect("re-import info");
    assert_eq!(reimport.source_path, "InvoiceAccSub.rpt");

    let verify = rpt(&["verify", input.to_str().unwrap(), output.to_str().unwrap()]);
    let report = String::from_utf8_lossy(&verify.stdout);
    assert!(report.contains("stream Subdocument 1/Contents: changed"), "{report}");
    assert!(report.contains("0x0142") && report.contains("content changed"), "{report}");
}
