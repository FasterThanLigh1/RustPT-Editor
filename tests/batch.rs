//! `rpt batch` over a folder mixing good reports, a truncated one and a non-report file.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use rpt_save_spike::inspect::PartListing;
use rpt_save_spike::rpt_file::RptFile;

const FIXTURES: [&str; 4] =
    ["02_product_catalog.rpt", "22_shared_variables.rpt", "SportsTeams.rpt", "Top5USAsubCanada.rpt"];

fn fixture(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/public").join(name);
    assert!(path.exists(), "missing {}: run scripts/fetch-fixtures.sh", path.display());
    path
}

fn rpt(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rpt")).args(args).output().expect("run rpt")
}

/// Every text run and formula body of at least 6 characters, in every report of every fixture,
/// except text that also occurs inside an object or formula name (names may be shown).
fn fixture_texts() -> Vec<String> {
    let mut texts = Vec::new();
    let mut names = Vec::new();
    for name in FIXTURES {
        let file = RptFile::open(&fixture(name)).unwrap();
        for part in &file.parts {
            let listing = PartListing::of(part);
            names.extend(listing.objects.iter().map(|object| object.name.clone()));
            names.extend(listing.formulas.iter().map(|formula| formula.name.clone()));
            let runs = listing.objects.iter().flat_map(|object| object.text_runs.iter().map(|run| run.text.clone()));
            let bodies = listing.formulas.iter().map(|formula| formula.text.clone());
            texts.extend(runs.chain(bodies).map(|text| text.trim().to_string()).filter(|text| text.chars().count() >= 6));
        }
    }
    texts.retain(|text| !names.iter().any(|name| name.contains(text.as_str())));
    texts
}

#[test]
fn batch_reports_results_without_report_text() {
    let root = std::env::temp_dir().join(format!("rpt-batch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let input = root.join("in");
    let output = root.join("out");
    std::fs::create_dir_all(input.join("nested")).unwrap();
    for name in FIXTURES {
        std::fs::copy(fixture(name), input.join(name)).unwrap();
    }
    std::fs::copy(fixture("SportsTeams.rpt"), input.join("nested/Upper.RPT")).unwrap();
    let truncated = std::fs::read(fixture("SportsTeams.rpt")).unwrap()[..4000].to_vec();
    std::fs::write(input.join("truncated.rpt"), truncated).unwrap();
    std::fs::write(input.join("notes.txt"), "not a report").unwrap();

    let run = rpt(&["batch", input.to_str().unwrap(), output.to_str().unwrap()]);
    assert_eq!(run.status.code(), Some(1), "{}", String::from_utf8_lossy(&run.stderr));

    let save_report = std::fs::read_to_string(output.join("SAVE_REPORT.md")).unwrap();
    let checklist = std::fs::read_to_string(output.join("CHECKLIST.md")).unwrap();
    assert!(save_report.contains("| truncated.rpt | - | inspect | FAIL |"), "{save_report}");
    assert!(save_report.contains("nested/Upper.RPT"), "{save_report}");
    assert!(!save_report.contains("notes.txt"), "{save_report}");
    assert!(save_report.contains("FAIL: 1"), "{save_report}");
    assert!(save_report.contains("| Subdocument 1 | set-formula-restore | PASS |"), "{save_report}");
    assert!(save_report.contains("SKIP | no text object"), "{save_report}");
    assert!(checklist.contains("subreport \"CanadaOrders.rpt\""), "{checklist}");
    assert!(output.join("nested/Upper.move.main.rpt").exists());

    let texts = fixture_texts();
    assert!(texts.len() > 10, "too few fixture texts to make this check meaningful");
    for text in &texts {
        assert!(!save_report.contains(text.as_str()), "SAVE_REPORT.md leaks {text:?}");
        assert!(!checklist.contains(text.as_str()), "CHECKLIST.md leaks {text:?}");
    }

    let rerun = rpt(&["batch", input.to_str().unwrap(), output.to_str().unwrap()]);
    assert_eq!(rerun.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&rerun.stderr).contains("--force"));
    let forced = rpt(&["batch", input.to_str().unwrap(), output.to_str().unwrap(), "--force"]);
    assert_eq!(forced.status.code(), Some(1), "{}", String::from_utf8_lossy(&forced.stderr));
}
