use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};

use rpt_save_spike::edit::{self, PlannedEdit};
use rpt_save_spike::rpt_file::RptFile;
use rpt_save_spike::session::Bounds;
use rpt_save_spike::batch::{self, Outcome};
use rpt_save_spike::sections::{self, Place};
use rpt_save_spike::{inspect, lines, save, scrub, structure, verify};

#[derive(Parser)]
#[command(name = "rpt", about = "Inspect, edit and save Crystal Reports .rpt files")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Show reports, sections, objects and counts. Report text only with --show-text.
    Inspect {
        file: PathBuf,
        #[arg(long)]
        show_text: bool,
    },
    /// Save a copy with every Contents stream re-encoded and no record changed.
    Roundtrip {
        #[command(flatten)]
        files: InOut,
    },
    /// Move an object (twips).
    Move {
        #[command(flatten)]
        files: InOut,
        #[arg(long)]
        report: String,
        #[arg(long)]
        object: String,
        #[arg(long)]
        left: i64,
        #[arg(long)]
        top: i64,
    },
    /// Resize an object (twips).
    Resize {
        #[command(flatten)]
        files: InOut,
        #[arg(long)]
        report: String,
        #[arg(long)]
        object: String,
        #[arg(long)]
        width: i64,
        #[arg(long)]
        height: i64,
    },
    /// Replace one run of a text object.
    SetText {
        #[command(flatten)]
        files: InOut,
        #[arg(long)]
        report: String,
        #[arg(long)]
        object: String,
        #[arg(long)]
        run: usize,
        #[arg(long)]
        text: String,
    },
    /// Replace a formula's body.
    SetFormula {
        #[command(flatten)]
        files: InOut,
        #[arg(long)]
        report: String,
        #[arg(long)]
        formula: String,
        #[arg(long)]
        text: String,
    },
    /// Copy a text object within its section to a new position (twips).
    Duplicate {
        #[command(flatten)]
        files: InOut,
        #[arg(long)]
        report: String,
        #[arg(long)]
        object: String,
        #[arg(long)]
        left: i32,
        #[arg(long)]
        top: i32,
        #[arg(long)]
        name: Option<String>,
    },
    /// Add a one-line text object to a section (twips).
    AddText {
        #[command(flatten)]
        files: InOut,
        #[arg(long)]
        report: String,
        #[arg(long)]
        section: String,
        #[command(flatten)]
        bounds: BoundsArgs,
        #[arg(long)]
        text: String,
        #[arg(long)]
        name: Option<String>,
    },
    /// Add a field object for a database field the report already defines (twips).
    AddField {
        #[command(flatten)]
        files: InOut,
        #[arg(long)]
        report: String,
        #[arg(long)]
        section: String,
        /// `table.field`
        #[arg(long)]
        field: String,
        #[command(flatten)]
        bounds: BoundsArgs,
        #[arg(long)]
        name: Option<String>,
    },
    /// Delete a text, field heading, field, line or box object.
    Delete {
        #[command(flatten)]
        files: InOut,
        #[arg(long)]
        report: String,
        #[arg(long)]
        object: String,
    },
    /// Add an empty section after another one in the same area (twips).
    AddSection {
        #[command(flatten)]
        files: InOut,
        #[arg(long)]
        report: String,
        #[arg(long)]
        after: String,
        #[arg(long)]
        height: i32,
        #[arg(long)]
        name: Option<String>,
    },
    /// Set a section's height (twips).
    ResizeSection {
        #[command(flatten)]
        files: InOut,
        #[arg(long)]
        report: String,
        #[arg(long)]
        section: String,
        #[arg(long)]
        height: i32,
    },
    /// Move a section before or after another section of the same area.
    MoveSection {
        #[command(flatten)]
        files: InOut,
        #[arg(long)]
        report: String,
        #[arg(long)]
        section: String,
        #[arg(long, conflicts_with = "after", required_unless_present = "after")]
        before: Option<String>,
        #[arg(long)]
        after: Option<String>,
    },
    /// Move every object in a section up (negative) or down (twips).
    ShiftSection {
        #[command(flatten)]
        files: InOut,
        #[arg(long)]
        report: String,
        #[arg(long)]
        section: String,
        #[arg(long, allow_hyphen_values = true)]
        dy: i32,
    },
    /// Add a plain text line to a text object after one of its lines (counted from 1).
    AddLine {
        #[command(flatten)]
        files: InOut,
        #[arg(long)]
        report: String,
        #[arg(long)]
        object: String,
        #[arg(long)]
        after: usize,
        #[arg(long)]
        text: String,
    },
    /// Delete a line (counted from 1) of a text object, with any field in it.
    DeleteLine {
        #[command(flatten)]
        files: InOut,
        #[arg(long)]
        report: String,
        #[arg(long)]
        object: String,
        #[arg(long)]
        line: usize,
    },
    /// Set the line spacing of every line of a text object, as a multiple of the line height.
    SetLineSpacing {
        #[command(flatten)]
        files: InOut,
        #[arg(long)]
        report: String,
        #[arg(long)]
        object: String,
        #[arg(long, allow_hyphen_values = true)]
        multiple: f64,
    },
    /// Clear author metadata; warn about what still needs a manual check.
    Scrub {
        #[command(flatten)]
        files: InOut,
    },
    /// Run every operation on every .rpt under a folder; write SAVE_REPORT.md and CHECKLIST.md.
    Batch {
        input_dir: PathBuf,
        output_dir: PathBuf,
        /// Overwrite existing outputs and reports.
        #[arg(long)]
        force: bool,
    },
    /// List every changed stream and record between two files.
    Verify {
        before: PathBuf,
        after: PathBuf,
        #[arg(long)]
        show_text: bool,
    },
}

#[derive(Args)]
struct BoundsArgs {
    #[arg(long)]
    left: i32,
    #[arg(long)]
    top: i32,
    #[arg(long)]
    width: i32,
    #[arg(long)]
    height: i32,
}

impl BoundsArgs {
    fn bounds(&self) -> Bounds {
        Bounds { left: self.left, top: self.top, width: self.width, height: self.height }
    }
}

#[derive(Args)]
struct InOut {
    input: PathBuf,
    output: PathBuf,
    /// Overwrite the output file if it exists.
    #[arg(long)]
    force: bool,
}

impl Command {
    fn input_path(&self) -> &Path {
        match self {
            Command::Inspect { file, .. } => file,
            Command::Verify { before, .. } => before,
            Command::Batch { input_dir, .. } => input_dir,
            Command::Roundtrip { files }
            | Command::Scrub { files }
            | Command::Move { files, .. }
            | Command::Resize { files, .. }
            | Command::SetText { files, .. }
            | Command::SetFormula { files, .. }
            | Command::Duplicate { files, .. }
            | Command::AddText { files, .. }
            | Command::AddField { files, .. }
            | Command::Delete { files, .. }
            | Command::AddSection { files, .. }
            | Command::ResizeSection { files, .. }
            | Command::MoveSection { files, .. }
            | Command::ShiftSection { files, .. }
            | Command::AddLine { files, .. }
            | Command::DeleteLine { files, .. }
            | Command::SetLineSpacing { files, .. } => &files.input,
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let input = cli.command.input_path().display().to_string();
    std::panic::set_hook(Box::new(|_| {}));
    match std::panic::catch_unwind(|| run(cli.command)) {
        Ok(Ok(code)) => code,
        Ok(Err(error)) => {
            eprintln!("error: {error:#}");
            ExitCode::from(2)
        }
        Err(_) => {
            eprintln!("error: {input}: internal decoder error (please report)");
            ExitCode::from(2)
        }
    }
}

fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::Inspect { file, show_text } => {
            print!("{}", inspect::render(&open(&file)?, show_text));
            Ok(ExitCode::SUCCESS)
        }
        Command::Verify { before, after, show_text } => {
            let comparison = verify::compare(&open(&before)?, &open(&after)?)?;
            print!("{}", verify::render(&comparison, show_text));
            Ok(if comparison.records_identical() { ExitCode::SUCCESS } else { ExitCode::from(1) })
        }
        Command::Batch { input_dir, output_dir, force } => {
            let summary = batch::run(&input_dir, &output_dir, force)?;
            println!(
                "{} files, {} operations: {} PASS, {} FAIL, {} SKIP. See {} and {}",
                summary.file_count,
                summary.results.len(),
                summary.count(Outcome::Pass),
                summary.count(Outcome::Fail),
                summary.count(Outcome::Skip),
                output_dir.join("SAVE_REPORT.md").display(),
                output_dir.join("CHECKLIST.md").display(),
            );
            Ok(if summary.count(Outcome::Fail) == 0 { ExitCode::SUCCESS } else { ExitCode::from(1) })
        }
        Command::Roundtrip { files } => apply(&files, edit::roundtrip),
        Command::Scrub { files } => {
            let code = apply(&files, scrub::scrub)?;
            eprint!("{}", scrub::warning(&open(&files.input)?));
            Ok(code)
        }
        Command::Move { files, report, object, left, top } => {
            apply(&files, |file| edit::move_object(file, &report, &object, left, top))
        }
        Command::Resize { files, report, object, width, height } => {
            apply(&files, |file| edit::resize_object(file, &report, &object, width, height))
        }
        Command::SetText { files, report, object, run, text } => {
            apply(&files, |file| edit::set_text(file, &report, &object, run, &text))
        }
        Command::SetFormula { files, report, formula, text } => {
            apply(&files, |file| edit::set_formula(file, &report, &formula, &text))
        }
        Command::Duplicate { files, report, object, left, top, name } => {
            apply(&files, |file| structure::duplicate(file, &report, &object, left, top, name.as_deref()))
        }
        Command::AddText { files, report, section, bounds, text, name } => {
            apply(&files, |file| structure::add_text(file, &report, &section, bounds.bounds(), &text, name.as_deref()))
        }
        Command::AddField { files, report, section, field, bounds, name } => {
            apply(&files, |file| structure::add_field(file, &report, &section, &field, bounds.bounds(), name.as_deref()))
        }
        Command::Delete { files, report, object } => apply(&files, |file| structure::delete(file, &report, &object)),
        Command::AddSection { files, report, after, height, name } => {
            apply(&files, |file| structure::add_section(file, &report, &after, height, name.as_deref()))
        }
        Command::ResizeSection { files, report, section, height } => {
            apply(&files, |file| sections::plan_resize(file, &report, &section, height))
        }
        Command::MoveSection { files, report, section, before, after } => {
            let place = match (before, after) {
                (Some(target), _) => Place::Before(target),
                (None, Some(target)) => Place::After(target),
                (None, None) => unreachable!("clap requires --before or --after"),
            };
            apply(&files, |file| sections::plan_move(file, &report, &section, &place))
        }
        Command::ShiftSection { files, report, section, dy } => {
            apply(&files, |file| sections::plan_shift(file, &report, &section, dy))
        }
        Command::AddLine { files, report, object, after, text } => {
            let after = from_one(after)?;
            apply(&files, |file| lines::plan_add_line(file, &report, &object, after, &text))
        }
        Command::DeleteLine { files, report, object, line } => {
            let line = from_one(line)?;
            apply(&files, |file| lines::plan_delete_line(file, &report, &object, line))
        }
        Command::SetLineSpacing { files, report, object, multiple } => {
            apply(&files, |file| lines::plan_line_spacing(file, &report, &object, multiple))
        }
    }
}

/// A line number counted from 1 as an index counted from 0.
fn from_one(line: usize) -> Result<usize> {
    line.checked_sub(1).ok_or_else(|| anyhow::anyhow!("lines are counted from 1"))
}

fn apply(files: &InOut, plan: impl FnOnce(&RptFile) -> Result<PlannedEdit>) -> Result<ExitCode> {
    save::check_output_path(&files.input, &files.output, files.force)?;
    let before = open(&files.input)?;
    let planned = plan(&before).with_context(|| files.input.display().to_string())?;
    edit::save_edit(&files.input, &before, &planned, &files.output, files.force)
        .with_context(|| files.input.display().to_string())?;
    if let Some(check) = planned.expectation.listing_check() {
        println!("{}", check.describe());
    }
    println!("wrote {}", files.output.display());
    Ok(ExitCode::SUCCESS)
}

fn open(path: &Path) -> Result<RptFile> {
    RptFile::open(path).with_context(|| path.display().to_string())
}
