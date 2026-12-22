//! `rpt batch`: run every operation on every `.rpt` under a folder, then write `SAVE_REPORT.md`
//! (results only) and `CHECKLIST.md` (what to check by hand in Crystal Reports).
//!
//! Reasons written to either file come from a fixed set of messages plus stream paths, record types
//! and object or formula names — never report text, because these files may be shared.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::edit::{self, PlannedEdit};
use crate::inspect::{FormulaInfo, PartListing};
use crate::rpt_file::{ReportPart, RptFile};
use crate::{save, scrub, verify};

const NUDGE_TWIPS: i32 = 144;
const VIETNAMESE_SUFFIX: &str = " – Kiểm tra lưu tiếng Việt";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Fail,
    Skip,
}

#[derive(Debug, Clone)]
pub struct OperationResult {
    /// The input path relative to the batch folder.
    pub file: String,
    /// `-`, `main` or `Subdocument N`.
    pub report: String,
    pub operation: &'static str,
    pub outcome: Outcome,
    pub reason: String,
    /// The written file, relative to the output folder, when the operation passed.
    pub output: Option<String>,
    /// What to look for in Crystal Reports, in words.
    pub expected_change: String,
}

pub struct BatchSummary {
    pub results: Vec<OperationResult>,
    pub file_count: usize,
}

impl BatchSummary {
    pub fn count(&self, outcome: Outcome) -> usize {
        self.results.iter().filter(|result| result.outcome == outcome).count()
    }
}

pub fn run(input_dir: &Path, output_dir: &Path, force: bool) -> Result<BatchSummary> {
    if !input_dir.is_dir() {
        bail!("{}: not a folder", input_dir.display());
    }
    let report_paths = [output_dir.join("SAVE_REPORT.md"), output_dir.join("CHECKLIST.md")];
    for path in &report_paths {
        if path.exists() && !force {
            bail!("{}: already exists; pass --force to overwrite it", path.display());
        }
    }
    std::fs::create_dir_all(output_dir)?;
    let files = find_reports(input_dir, output_dir)?;
    let mut results = Vec::new();
    for path in &files {
        let relative = path.strip_prefix(input_dir).unwrap_or(path);
        results.extend(FileRun::new(path, relative, output_dir, force).run());
    }
    let summary = BatchSummary { results, file_count: files.len() };
    save::write_atomically(&report_paths[0], save_report(&summary).as_bytes())?;
    save::write_atomically(&report_paths[1], checklist(&summary).as_bytes())?;
    Ok(summary)
}

/// Every `.rpt` under `dir`, sorted, skipping anything inside `output_dir`.
fn find_reports(dir: &Path, output_dir: &Path) -> Result<Vec<PathBuf>> {
    let skip = output_dir.canonicalize().ok();
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        if skip.is_some() && current.canonicalize().ok() == skip {
            continue;
        }
        for entry in std::fs::read_dir(&current)? {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("rpt")) {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// One input file's operations.
struct FileRun<'a> {
    input: &'a Path,
    relative: String,
    output_folder: PathBuf,
    output_root: &'a Path,
    stem: String,
    force: bool,
    results: Vec<OperationResult>,
}

/// What an operation needs: its name, which report, the file it writes, and what changes.
struct Step {
    operation: &'static str,
    report: String,
    output_name: String,
    expected_change: String,
}

impl<'a> FileRun<'a> {
    fn new(input: &'a Path, relative: &Path, output_root: &'a Path, force: bool) -> FileRun<'a> {
        FileRun {
            input,
            relative: relative.display().to_string(),
            output_folder: output_root.join(relative.parent().unwrap_or(Path::new(""))),
            output_root,
            stem: relative.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default(),
            force,
            results: Vec::new(),
        }
    }

    fn run(mut self) -> Vec<OperationResult> {
        let opened = guarded(|| RptFile::open(self.input).map_err(|_| unreadable()));
        let file = match opened {
            Ok(file) => file,
            Err(reason) => {
                self.record_failure("-", "inspect", reason);
                return self.results;
            }
        };
        self.record("-", "inspect", Outcome::Pass, String::new(), None, "nothing (read only)".into());
        if let Err(reason) = std::fs::create_dir_all(&self.output_folder) {
            self.record_failure("-", "roundtrip", format!("cannot create the output folder: {}", reason.kind()));
            return self.results;
        }

        let roundtrip = self.step("roundtrip", "-", "nothing visible; every report was re-encoded".into());
        self.execute(&file, roundtrip, edit::roundtrip(&file));
        for part in parts_to_test(&file) {
            self.run_part(&file, part);
        }
        let scrub = self.step("scrub", "-", "nothing visible; author metadata cleared".into());
        self.execute(&file, scrub, scrub::scrub(&file));
        self.results
    }

    fn run_part(&mut self, file: &RptFile, part: &ReportPart) {
        let report = report_label(part);
        let place = place_label(part);
        let listing = PartListing::of(part);

        match listing.objects.iter().find(|object| object.records.is_some()) {
            Some(object) => {
                let moved = self.step("move", &report, format!("{place} › {} moved 0.1 in right and down", object.name));
                self.execute(file, moved, edit::move_object(
                    file, &part.label, &object.name,
                    i64::from(object.left + NUDGE_TWIPS), i64::from(object.top + NUDGE_TWIPS),
                ));
                let resized = self.step("resize", &report, format!("{place} › {} is 0.1 in wider and taller", object.name));
                self.execute(file, resized, edit::resize_object(
                    file, &part.label, &object.name,
                    i64::from(object.width + NUDGE_TWIPS), i64::from(object.height + NUDGE_TWIPS),
                ));
            }
            None => {
                self.record(&report, "move", Outcome::Skip, "no editable object".into(), None, String::new());
                self.record(&report, "resize", Outcome::Skip, "no editable object".into(), None, String::new());
            }
        }

        match listing.objects.iter().find(|object| !object.text_runs.is_empty()) {
            Some(object) => {
                let original = &object.text_runs[0].text;
                let longer = format!("{original}{VIETNAMESE_SUFFIX}");
                let step = self.step("set-text-longer", &report, format!(
                    "{place} › {} run 0 ends with \"{}\" and Vietnamese letters show correctly",
                    object.name, VIETNAMESE_SUFFIX.trim()
                ));
                self.execute(file, step, edit::set_text(file, &part.label, &object.name, 0, &longer));
                let half: String = original.chars().take(original.chars().count() / 2).collect();
                if half.is_empty() {
                    self.record(&report, "set-text-shorter", Outcome::Skip, "text run too short to shorten".into(), None, String::new());
                } else {
                    let step = self.step("set-text-shorter", &report, format!("{place} › {} run 0 shows only its first half", object.name));
                    self.execute(file, step, edit::set_text(file, &part.label, &object.name, 0, &half));
                }
            }
            None => {
                self.record(&report, "set-text-longer", Outcome::Skip, "no text object".into(), None, String::new());
                self.record(&report, "set-text-shorter", Outcome::Skip, "no text object".into(), None, String::new());
            }
        }

        match listing.formulas.first() {
            Some(formula) => self.run_formula(file, part, &report, &place, formula),
            None => {
                self.record(&report, "set-formula-longer", Outcome::Skip, "no formula".into(), None, String::new());
                self.record(&report, "set-formula-restore", Outcome::Skip, "no formula".into(), None, String::new());
            }
        }
    }

    /// Grows a formula by a comment line, then restores the original body from that output and
    /// checks the result decodes exactly like the input.
    fn run_formula(&mut self, file: &RptFile, part: &ReportPart, report: &str, place: &str, formula: &FormulaInfo) {
        let (name, body) = (formula.name.as_str(), formula.text.as_str());
        let comment = if formula.syntax == Some(1) { "' rpt kiểm tra" } else { "// rpt kiểm tra" };
        let longer = format!("{body}\n{comment}");
        let step = self.step("set-formula-longer", report, format!(
            "{place} › formula @{name} ends with the comment line \"{comment}\"; Check finds no errors"
        ));
        let grown_path = self.output_folder.join(&step.output_name);
        if !self.execute(file, step, edit::set_formula(file, &part.label, name, &longer)) {
            self.record(report, "set-formula-restore", Outcome::Skip, "set-formula-longer failed".into(), None, String::new());
            return;
        }
        let grown = match guarded(|| RptFile::open(&grown_path).map_err(|_| "the grown output does not re-open".to_string())) {
            Ok(grown) => grown,
            Err(reason) => return self.record_failure(report, "set-formula-restore", reason),
        };
        let step = self.step("set-formula-restore", report, format!("{place} › formula @{name} is back to its original body"));
        let restored_path = self.output_folder.join(&step.output_name);
        if self.execute(&grown, step, edit::set_formula(&grown, &part.label, name, body)) {
            let identical = guarded(|| {
                let restored = RptFile::open(&restored_path).map_err(|_| "the restored output does not re-open".to_string())?;
                let comparison = verify::compare(file, &restored).map_err(|_| "cannot compare with the input".to_string())?;
                verify::expect_records_identical(&comparison).map_err(|error| error.to_string())
            });
            if let Err(reason) = identical {
                let last = self.results.last_mut().expect("restore result was just recorded");
                last.outcome = Outcome::Fail;
                last.reason = format!("restored file differs from the input: {reason}");
                last.output = None;
            }
        }
    }

    fn step(&self, operation: &'static str, report: &str, expected_change: String) -> Step {
        let token = match report {
            "-" => String::new(),
            "main" => ".main".to_string(),
            other => format!(".sub{}", other.trim_start_matches("Subdocument ")),
        };
        Step {
            operation,
            report: report.to_string(),
            output_name: format!("{}.{operation}{token}.rpt", self.stem),
            expected_change,
        }
    }

    /// Writes one operation's output after checking it, and records the outcome. True on PASS.
    fn execute(&mut self, before: &RptFile, step: Step, planned: Result<PlannedEdit>) -> bool {
        let output = self.output_folder.join(&step.output_name);
        let result = guarded(|| check_and_write(before, planned, &output, self.force));
        let relative_output = output.strip_prefix(self.output_root).unwrap_or(&output).display().to_string();
        match result {
            Ok(()) => {
                self.record(&step.report, step.operation, Outcome::Pass, String::new(), Some(relative_output), step.expected_change);
                true
            }
            Err(reason) => {
                self.record_failure(&step.report, step.operation, reason);
                false
            }
        }
    }

    fn record_failure(&mut self, report: &str, operation: &'static str, reason: String) {
        self.record(report, operation, Outcome::Fail, reason, None, String::new());
    }

    fn record(&mut self, report: &str, operation: &'static str, outcome: Outcome, reason: String, output: Option<String>, expected_change: String) {
        self.results.push(OperationResult {
            file: self.relative.clone(),
            report: report.to_string(),
            operation,
            outcome,
            reason,
            output,
            expected_change,
        });
    }
}

/// The same checks as a single command, but every failure becomes a fixed, text-free reason.
fn check_and_write(before: &RptFile, planned: Result<PlannedEdit>, output: &Path, force: bool) -> Result<(), String> {
    if output.exists() && !force {
        return Err("output file already exists; pass --force".into());
    }
    let planned = planned.map_err(|_| "edit refused before writing; run the single command for details".to_string())?;
    let new_bytes = if planned.replacements.is_empty() {
        before.bytes.clone()
    } else {
        save::replace_streams(&before.bytes, &planned.replacements)
            .map_err(|_| "could not build the output container".to_string())?
    };
    let after = RptFile::from_bytes(new_bytes.clone()).map_err(|_| "the output does not re-open".to_string())?;
    let comparison = verify::compare(before, &after).map_err(|_| "cannot compare the output with the input".to_string())?;
    // Expectation messages hold only stream paths, record paths and record types.
    planned.expectation.check(&comparison).map_err(|error| format!("unexpected changes: {error}"))?;
    save::write_atomically(output, &new_bytes).map_err(|_| "could not write the output file".to_string())
}

fn guarded<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err("internal decoder error (please report)".into()))
}

fn unreadable() -> String {
    "not a readable Crystal Reports file; run `rpt inspect` on it for details".into()
}

/// The main report and the first subreport, when there is one.
fn parts_to_test(file: &RptFile) -> impl Iterator<Item = &ReportPart> {
    file.parts.iter().take(2)
}

fn report_label(part: &ReportPart) -> String {
    match part.subdocument_index {
        None => "main".into(),
        Some(index) => format!("Subdocument {index}"),
    }
}

/// Where to look in the designer: the main report or a subreport by its name.
fn place_label(part: &ReportPart) -> String {
    match part.subdocument_index {
        None => "main report".into(),
        Some(_) => format!("subreport \"{}\"", part.label),
    }
}

fn outcome_label(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Pass => "PASS",
        Outcome::Fail => "FAIL",
        Outcome::Skip => "SKIP",
    }
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

pub fn save_report(summary: &BatchSummary) -> String {
    let mut out = format!(
        "# Save report\n\nFiles: {}  \nOperations: {}  \nPASS: {}  \nFAIL: {}  \nSKIP: {}\n\n\
         | File | Report | Operation | Result | Reason |\n|---|---|---|---|---|\n",
        summary.file_count,
        summary.results.len(),
        summary.count(Outcome::Pass),
        summary.count(Outcome::Fail),
        summary.count(Outcome::Skip),
    );
    for result in &summary.results {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            cell(&result.file),
            cell(&result.report),
            result.operation,
            outcome_label(result.outcome),
            cell(&result.reason)
        ));
    }
    out
}

pub fn checklist(summary: &BatchSummary) -> String {
    let mut out = String::from(
        "# Crystal Reports checklist\n\n\
         Crystal Reports designer version: ________  \n\
         Crystal Reports runtime (Hsoft UAT) version: ________\n\n\
         ## Steps for each file\n\n\
         1. Open the file in the Crystal Reports designer. Pass: it opens with no error or repair dialog.\n\
         2. On the Design tab, look for the change in \"What changed\". Pass: you can see it, and nothing else moved.\n\
         3. Formula rows only: open Formula Workshop, select the formula, click Check. Pass: no errors.\n\
         4. Preview without refreshing data. Do not connect to a database.\n\
         5. Load the same file in the Hsoft UAT runtime and print-preview it. Use the file from this \
         folder, not a copy re-saved by the designer, which would hide runtime problems.\n\n\
         Write P or F in each column.\n\n\
         | File | Operation | What changed | Designer opens | Change visible | Formula Check OK | Runtime opens/prints | Notes |\n\
         |---|---|---|---|---|---|---|---|\n",
    );
    for result in summary.results.iter().filter(|result| result.output.is_some()) {
        let formula_column = if result.operation.starts_with("set-formula") { " " } else { "–" };
        out.push_str(&format!(
            "| {} | {} | {} |  |  | {formula_column} |  |  |\n",
            cell(result.output.as_deref().unwrap_or_default()),
            result.operation,
            cell(&result.expected_change),
        ));
    }
    out
}
