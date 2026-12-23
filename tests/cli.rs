//! End-to-end checks of the `rpt` binary against the public fixtures (`scripts/fetch-fixtures.sh`).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use rpt_save_spike::inspect::PartListing;
use rpt_save_spike::rpt_file::RptFile;

const CATALOG: &str = "02_product_catalog.rpt";
const SHARED_VARIABLES: &str = "22_shared_variables.rpt";
const SPORTS: &str = "SportsTeams.rpt";
const CANADA: &str = "Top5USAsubCanada.rpt";
const VIETNAMESE: &str = "Phiếu xét nghiệm – Bệnh viện Đa khoa tỉnh, một dòng dài hơn bản gốc";

fn fixture(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/public").join(name);
    assert!(path.exists(), "missing {}: run scripts/fetch-fixtures.sh", path.display());
    path
}

fn all_fixtures() -> Vec<PathBuf> {
    [CATALOG, SHARED_VARIABLES, SPORTS, CANADA].into_iter().map(fixture).collect()
}

fn rpt(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rpt")).args(args).output().expect("run rpt")
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn path_str(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// Runs an edit, then asserts verify sees a change confined to `stream`.
fn assert_edit(args: &[&str], input: &Path, output: &Path, stream: &str) -> String {
    let edit = rpt(args);
    assert!(edit.status.success(), "{}", text(&edit));
    let verify = rpt(&["verify", path_str(input), path_str(output)]);
    assert_eq!(verify.status.code(), Some(1), "{}", text(&verify));
    let report = text(&verify);
    let changed: Vec<&str> = report.lines().filter(|line| line.starts_with("stream ")).collect();
    assert_eq!(changed, vec![format!("stream {stream}: changed").as_str()], "{report}");
    report
}

fn first_object_of_kind(file: &Path, report: usize, kind: &str) -> String {
    let opened = RptFile::open(file).unwrap();
    let listing = PartListing::of(&opened.parts[report]);
    listing
        .objects
        .iter()
        .find(|object| object.kind == kind && object.records.is_some() && (kind != "Text" || !object.text_runs.is_empty()))
        .unwrap_or_else(|| panic!("no {kind} object in report {report}"))
        .name
        .clone()
}

#[test]
fn inspect_lists_subreports_and_hides_text_by_default() {
    let file = fixture(CATALOG);
    let default = text(&rpt(&["inspect", path_str(&file)]));
    let shown = text(&rpt(&["inspect", path_str(&file), "--show-text"]));
    let opened = RptFile::open(&file).unwrap();
    let listing = PartListing::of(&opened.parts[0]);
    let secrets: Vec<String> = listing
        .objects
        .iter()
        .flat_map(|object| object.text_runs.iter().map(|run| run.text.trim().to_string()))
        .chain(listing.formulas.iter().map(|formula| formula.text.trim().to_string()))
        .filter(|secret| secret.chars().count() >= 6)
        .collect();
    assert!(!secrets.is_empty());
    for secret in &secrets {
        assert!(!default.contains(secret.as_str()), "default inspect leaked {secret:?}");
    }
    assert!(shown.contains("MERIDIAN GLOBAL LOGISTICS"), "{shown}");

    let with_sub = text(&rpt(&["inspect", path_str(&fixture(SHARED_VARIABLES))]));
    assert!(with_sub.contains("report main [Contents]"), "{with_sub}");
    assert!(with_sub.contains("report \"InvoiceAccSub\" (Subdocument 1) [Subdocument 1/Contents]"), "{with_sub}");
}

#[test]
fn roundtrip_changes_no_record_in_any_report() {
    let dir = tempfile_dir();
    for input in all_fixtures() {
        let output = dir.join(input.file_name().unwrap());
        let run = rpt(&["roundtrip", path_str(&input), path_str(&output)]);
        assert!(run.status.success(), "{}", text(&run));
        let verify = rpt(&["verify", path_str(&input), path_str(&output)]);
        let report = text(&verify);
        assert_eq!(verify.status.code(), Some(0), "{report}");
        let opened = RptFile::open(&input).unwrap();
        for part in &opened.parts {
            assert!(report.contains(&format!("stream {}: re-encoded, records identical", part.stream_path)), "{report}");
        }
        let streams = report.lines().filter(|line| line.starts_with("stream ")).count();
        assert_eq!(streams, opened.parts.len(), "only Contents streams may differ: {report}");
    }
}

#[test]
fn move_and_resize_in_main_and_subreport() {
    let dir = tempfile_dir();
    let input = fixture(SHARED_VARIABLES);
    let sub_object = first_object_of_kind(&input, 1, "Field");

    let moved = dir.join("moved.rpt");
    let report = assert_edit(
        &["move", path_str(&input), path_str(&moved), "--report", "main", "--object", "DetName", "--left", "1440", "--top", "720"],
        &input, &moved, "Contents",
    );
    assert!(report.contains("left: 0 -> 1440") && report.contains("top: 20 -> 720"), "{report}");

    // 40000 twips needs the 4-byte narrowing form, so the record grows.
    let far = dir.join("far.rpt");
    assert_edit(
        &["move", path_str(&input), path_str(&far), "--report", "InvoiceAccSub", "--object", &sub_object, "--left", "40000", "--top", "10"],
        &input, &far, "Subdocument 1/Contents",
    );

    let resized = dir.join("resized.rpt");
    let report = assert_edit(
        &["resize", path_str(&input), path_str(&resized), "--report", "1", "--object", &sub_object, "--width", "2880", "--height", "300"],
        &input, &resized, "Subdocument 1/Contents",
    );
    assert!(report.contains("width:") && report.contains("-> 2880"), "{report}");
}

#[test]
fn text_grows_and_shrinks_with_vietnamese() {
    let dir = tempfile_dir();
    let input = fixture(CANADA);
    let sub_text = first_object_of_kind(&input, 1, "Text");

    let longer = dir.join("longer.rpt");
    assert_edit(
        &["set-text", path_str(&input), path_str(&longer), "--report", "main", "--object", "Text1", "--run", "0", "--text", VIETNAMESE],
        &input, &longer, "Contents",
    );
    let shown = text(&rpt(&["inspect", path_str(&longer), "--show-text"]));
    assert!(shown.contains(&format!("run 0: {VIETNAMESE}")), "{shown}");

    let shorter = dir.join("shorter.rpt");
    assert_edit(
        &["set-text", path_str(&input), path_str(&shorter), "--report", "CanadaOrders.rpt", "--object", &sub_text, "--run", "0", "--text", "Đ"],
        &input, &shorter, "Subdocument 1/Contents",
    );
}

#[test]
fn formula_grows_then_shrinks_back_to_identical() {
    let dir = tempfile_dir();
    let input = fixture(SHARED_VARIABLES);
    let original = {
        let opened = RptFile::open(&input).unwrap();
        PartListing::of(&opened.parts[0]).formula("LblTitle").unwrap().text.clone()
    };
    let grown = dir.join("grown.rpt");
    let grown_text = format!("{original}\n// rpt kiểm tra");
    assert_edit(
        &["set-formula", path_str(&input), path_str(&grown), "--report", "main", "--formula", "@LblTitle", "--text", &grown_text],
        &input, &grown, "Contents",
    );
    let restored = dir.join("restored.rpt");
    let run = rpt(&["set-formula", path_str(&grown), path_str(&restored), "--report", "main", "--formula", "LblTitle", "--text", &original]);
    assert!(run.status.success(), "{}", text(&run));
    let verify = rpt(&["verify", path_str(&input), path_str(&restored)]);
    assert_eq!(verify.status.code(), Some(0), "{}", text(&verify));

    let sub_formula = {
        let opened = RptFile::open(&input).unwrap();
        PartListing::of(&opened.parts[1]).formulas[0].name.clone()
    };
    let in_sub = dir.join("in_sub.rpt");
    assert_edit(
        &["set-formula", path_str(&input), path_str(&in_sub), "--report", "InvoiceAccSub", "--formula", &sub_formula, "--text", "\"x\""],
        &input, &in_sub, "Subdocument 1/Contents",
    );
}

#[test]
fn unknown_targets_and_nul_are_refused_without_output() {
    let dir = tempfile_dir();
    let input = fixture(SPORTS);
    let output = dir.join("never.rpt");
    let cases: Vec<Vec<&str>> = vec![
        vec!["move", path_str(&input), path_str(&output), "--report", "nope", "--object", "Text1", "--left", "1", "--top", "1"],
        vec!["move", path_str(&input), path_str(&output), "--report", "main", "--object", "Nope", "--left", "1", "--top", "1"],
        vec!["set-text", path_str(&input), path_str(&output), "--report", "main", "--object", "Text1", "--run", "9", "--text", "a"],
        vec!["set-formula", path_str(&input), path_str(&output), "--report", "main", "--formula", "Nope", "--text", "a"],
    ];
    for args in cases {
        let run = rpt(&args);
        assert_eq!(run.status.code(), Some(2), "{args:?}: {}", text(&run));
        assert!(!output.exists(), "{args:?} wrote a file");
    }
    // A command line cannot carry NUL, so this refusal is checked through the library.
    let opened = RptFile::open(&input).unwrap();
    let error = rpt_save_spike::edit::set_text(&opened, "main", "Text1", 0, "a\u{0}b").err().unwrap();
    assert!(error.to_string().contains("U+0000"), "{error}");
}

#[test]
fn section_commands_print_one_line_and_refuse_without_output() {
    let dir = tempfile_dir();
    let input = fixture(CANADA);
    let output = dir.join("section.rpt");
    let (input_path, output_path) = (path_str(&input), path_str(&output));
    let base = |command: &'static str| vec![command, input_path, output_path, "--report", "main"];

    let mut resize = base("resize-section");
    resize.extend(["--section", "TSection2", "--height", "900"]);
    assert_edit(&resize, &input, &output, "Contents");
    std::fs::remove_file(&output).unwrap();
    let mut shift = base("shift-section");
    shift.extend(["--section", "TSection2", "--dy", "-60"]);
    assert!(text(&rpt(&shift)).starts_with("shifted TSection2 by -60 twips"));
    std::fs::remove_file(&output).unwrap();
    let mut moved = base("move-section");
    moved.extend(["--section", "TSection6", "--before", "TSection5"]);
    let report = assert_edit(&moved, &input, &output, "Contents");
    assert!(report.contains("ReportHeaderBand [Contents]: moved"), "{report}");
    std::fs::remove_file(&output).unwrap();

    let refusals: Vec<(Vec<&str>, &str)> = vec![
        (["--section", "TSection2", "--height", "400"].to_vec(), "at least 468 twips"),
        (["--section", "Nope", "--height", "400"].to_vec(), "no section named `Nope`"),
        (["--section", "TSection3", "--dy", "60"].to_vec(), "can shift down by at most"),
        (["--section", "TSection4", "--dy", "10"].to_vec(), "`Box2` ends in section `TSection6`"),
        (["--section", "TSection6", "--before", "TSection3"].to_vec(), "one of: TSection4, TSection5"),
        (["--section", "TSection6", "--before", "TSection4"].to_vec(), "above the section it starts in"),
    ];
    for (args, expected) in refusals {
        let command = match args[2] {
            "--height" => "resize-section",
            "--dy" => "shift-section",
            _ => "move-section",
        };
        let mut full = base(command);
        full.extend(args);
        let run = rpt(&full);
        assert_eq!(run.status.code(), Some(2), "{full:?}: {}", text(&run));
        assert!(text(&run).contains(expected), "{full:?}: {}", text(&run));
        assert!(!output.exists(), "{full:?} wrote a file");
    }
    let mut no_place = base("move-section");
    no_place.extend(["--section", "TSection6"]);
    assert!(!rpt(&no_place).status.success());
}

#[test]
fn input_is_never_modified_and_outputs_are_not_clobbered() {
    let dir = tempfile_dir();
    let input = dir.join("input.rpt");
    std::fs::copy(fixture(SPORTS), &input).unwrap();
    let bytes_before = std::fs::read(&input).unwrap();
    let modified_before = std::fs::metadata(&input).unwrap().modified().unwrap();
    let output = dir.join("out.rpt");

    assert!(rpt(&["roundtrip", path_str(&input), path_str(&output)]).status.success());
    std::fs::write(&output, b"keep me").unwrap();
    let refused = rpt(&["roundtrip", path_str(&input), path_str(&output)]);
    assert_eq!(refused.status.code(), Some(2));
    assert!(text(&refused).contains("--force"));
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");

    assert!(rpt(&["roundtrip", path_str(&input), path_str(&output), "--force"]).status.success());
    assert_ne!(std::fs::read(&output).unwrap(), b"keep me");

    let same = rpt(&["roundtrip", path_str(&input), path_str(&input), "--force"]);
    assert_eq!(same.status.code(), Some(2));

    let failing = rpt(&["move", path_str(&input), path_str(&dir.join("x.rpt")), "--report", "main", "--object", "Nope", "--left", "1", "--top", "1"]);
    assert_eq!(failing.status.code(), Some(2));

    assert_eq!(std::fs::read(&input).unwrap(), bytes_before);
    assert_eq!(std::fs::metadata(&input).unwrap().modified().unwrap(), modified_before);
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().contains("rpt-tmp"))
        .collect();
    assert!(leftovers.is_empty(), "temp files left behind");
}

#[test]
fn bad_inputs_give_one_line_errors() {
    let dir = tempfile_dir();
    let empty = dir.join("empty.rpt");
    std::fs::write(&empty, b"").unwrap();
    let plain = dir.join("notes.rpt");
    std::fs::write(&plain, b"just some text").unwrap();
    let no_contents = dir.join("other.rpt");
    {
        let mut container = cfb::create(&no_contents).unwrap();
        std::io::Write::write_all(&mut container.create_stream("/WordDocument").unwrap(), b"hello").unwrap();
        container.flush().unwrap();
    }
    let missing = dir.join("missing.rpt");
    let cases = [
        (&empty, "empty"),
        (&plain, "not a Crystal Reports"),
        (&no_contents, "Contents"),
        (&missing, "file not found"),
    ];
    for (path, expected) in cases {
        let run = rpt(&["inspect", path_str(path)]);
        let message = String::from_utf8_lossy(&run.stderr).to_string();
        assert_eq!(run.status.code(), Some(2), "{message}");
        assert_eq!(message.trim().lines().count(), 1, "{message}");
        assert!(message.contains(path_str(path)) && message.contains(expected), "{message}");
    }
}

fn tempfile_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "rpt-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn line_commands_count_lines_from_one_and_refuse_without_output() {
    let dir = tempfile_dir();
    let input = fixture(CATALOG);
    let output = dir.join("lines.rpt");
    let (input_path, output_path) = (path_str(&input), path_str(&output));
    let base = |command: &'static str| vec![command, input_path, output_path, "--report", "main", "--object", "Text3"];

    let mut add = base("add-line");
    add.extend(["--after", "1", "--text", "Dòng hai"]);
    assert!(text(&rpt(&add)).starts_with("added a line to Text3 after line 1"));
    std::fs::remove_file(&output).unwrap();
    let mut spacing = base("set-line-spacing");
    spacing.extend(["--multiple", "1.5"]);
    assert!(text(&rpt(&spacing)).starts_with("set the line spacing of Text3 to 1.5"));
    std::fs::remove_file(&output).unwrap();

    let refusals: Vec<(&str, Vec<&str>, &str)> = vec![
        ("add-line", vec!["--after", "0", "--text", "x"], "lines are counted from 1"),
        ("delete-line", vec!["--line", "1"], "only one line; delete the object instead"),
        ("set-line-spacing", vec!["--multiple", "-1"], "must be a positive number"),
    ];
    for (command, args, expected) in refusals {
        let mut full = base(command);
        full.extend(args);
        let run = rpt(&full);
        assert_eq!(run.status.code(), Some(2), "{full:?}: {}", text(&run));
        assert!(text(&run).contains(expected), "{full:?}: {}", text(&run));
        assert!(!output.exists(), "{full:?} wrote a file");
    }
}
