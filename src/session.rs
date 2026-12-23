//! An editing session: a working copy of one report, the undo and redo stacks, and Save As with
//! a check that only the edited records changed.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use rpt_reader::fields::FieldEdit;
use serde::{Deserialize, Serialize};

use crate::edit::{self, Expectation, PartEdit};
use crate::inspect::{ObjectInfo, PartListing, RecordAddress, spacing_multiple};
use crate::lines;
use crate::rpt_file::{ReportPart, RptFile};
use crate::save::{self, StreamReplacement};
use crate::sections::{self, Place};
use crate::verify::{self, AllowedChanges, EditedRecord, RecordChangeKind, RewrittenRun};

pub const MAX_HISTORY: usize = 200;
pub const MIN_SIZE_TWIPS: i32 = 15;

/// Object kinds whose move and resize passed a save test in Crystal Reports.
const MOVABLE_KINDS: [&str; 3] = ["Text", "FieldHeading", "Field"];

/// One change; parts are numbered as in the file, 0 being the main report.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Move { part: usize, objects: Vec<ObjectPosition> },
    Resize { part: usize, name: String, left: i32, top: i32, width: i32, height: i32 },
    SetText { part: usize, name: String, run: usize, text: String },
    SetFormula { part: usize, formula: String, text: String },
    ResizeSection { part: usize, section: String, height: i32 },
    MoveSection { part: usize, section: String, place: Place },
    ShiftSection { part: usize, section: String, dy: i32 },
    /// Lines are counted from 0.
    AddLine { part: usize, name: String, after: usize, text: String },
    DeleteLine { part: usize, name: String, line: usize },
    SetLineSpacing { part: usize, name: String, multiple: f64 },
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ObjectPosition {
    pub name: String,
    pub left: i32,
    pub top: i32,
}

/// Records to patch and the fields to write in each.
type PlannedPatches = Vec<(RecordAddress, Vec<(&'static str, FieldEdit)>)>;

struct Step {
    before: Vec<u8>,
    after: Vec<u8>,
}

pub struct EditSession {
    path: PathBuf,
    original: RptFile,
    working: RptFile,
    undo: Vec<Step>,
    redo: Vec<Step>,
    edited: BTreeSet<EditedRecord>,
    /// `(stream path, object name)` of text objects whose lines were added or removed.
    rewritten: BTreeSet<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Geometry {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunChange {
    pub index: usize,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectChange {
    pub name: String,
    pub before: Geometry,
    pub after: Geometry,
    pub runs: Vec<RunChange>,
    pub lines_before: usize,
    pub lines_after: usize,
    /// The first line's spacing as a multiple of the line height; `None` for an exact spacing.
    pub spacing_before: Option<f64>,
    pub spacing_after: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormulaChange {
    pub name: String,
    pub before: String,
    pub after: String,
}

/// A section's height and its place among the sections of its area, counted from 0.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionState {
    pub height: i32,
    pub place: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionChange {
    pub name: String,
    pub kind: String,
    pub before: SectionState,
    pub after: SectionState,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartChanges {
    pub part: String,
    pub objects: Vec<ObjectChange>,
    pub formulas: Vec<FormulaChange>,
    pub sections: Vec<SectionChange>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSummary {
    pub path: String,
    pub checked_records: usize,
    pub parts: Vec<PartChanges>,
}

impl EditSession {
    pub fn open(path: &Path) -> Result<EditSession> {
        let file = RptFile::open(path)?;
        Ok(EditSession::start(path.to_path_buf(), file))
    }

    fn start(path: PathBuf, file: RptFile) -> EditSession {
        let working = RptFile::from_bytes(file.bytes.clone()).expect("bytes that just opened re-open");
        EditSession { path, original: file, working, undo: Vec::new(), redo: Vec::new(), edited: BTreeSet::new(), rewritten: BTreeSet::new() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn working(&self) -> &RptFile {
        &self.working
    }

    /// The records the session edited, as paths in the opened file; Save As accepts changes only in these.
    pub fn edited_records(&self) -> Vec<EditedRecord> {
        self.edited.iter().cloned().collect()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn is_dirty(&self) -> bool {
        self.working.bytes != self.original.bytes
    }

    /// Whether a part can be edited: the main report always, subreports only when the file's
    /// subdocuments line up with its subreport list.
    pub fn part_is_editable(&self, part: usize) -> bool {
        part < self.working.parts.len() && (part == 0 || self.working.names_line_up)
    }

    pub fn object_is_movable(object: &ObjectInfo) -> bool {
        MOVABLE_KINDS.contains(&object.kind) && object.records.is_some()
    }

    /// Checks and applies a command; a refused command changes nothing.
    pub fn apply(&mut self, command: &Command) -> Result<()> {
        let part_index = command_part(command);
        if !self.part_is_editable(part_index) {
            bail!("this subreport cannot be edited: its streams do not line up with the subreport list");
        }
        let part = &self.working.parts[part_index];
        let part_stream = part.stream_path.clone();
        let PartEdit { replacement, edited, rewritten } = match command {
            Command::ResizeSection { section, height, .. } => sections::resize(part, section, *height)?,
            Command::MoveSection { section, place, .. } => sections::move_to(part, section, place)?,
            Command::ShiftSection { section, dy, .. } => sections::shift(part, section, *dy)?,
            Command::AddLine { name, after, text, .. } => lines::add_line(part, name, *after, text)?,
            Command::DeleteLine { name, line, .. } => lines::delete_line(part, name, *line)?,
            Command::SetLineSpacing { name, multiple, .. } => lines::set_line_spacing(part, name, *multiple)?,
            _ => self.patch(part, command)?,
        };
        // Paths are kept in the opened file's record order, which earlier section moves may differ from.
        let edited = verify::paths_in_before(&self.original.parts[part_index], part, edited);

        let new_bytes = save::replace_streams(&self.working.bytes, &[replacement])?;
        let new_file = RptFile::from_bytes(new_bytes).context("the edited report does not re-open")?;
        let before = std::mem::replace(&mut self.working, new_file).bytes;
        self.undo.push(Step { before, after: self.working.bytes.clone() });
        if self.undo.len() > MAX_HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.edited.extend(edited);
        self.rewritten.extend(rewritten.map(|object| (part_stream, object)));
        Ok(())
    }

    pub fn undo(&mut self) -> Result<()> {
        let step = self.undo.pop().ok_or_else(|| anyhow!("nothing to undo"))?;
        self.working = RptFile::from_bytes(step.before.clone())?;
        self.redo.push(step);
        Ok(())
    }

    pub fn redo(&mut self) -> Result<()> {
        let step = self.redo.pop().ok_or_else(|| anyhow!("nothing to redo"))?;
        self.working = RptFile::from_bytes(step.after.clone())?;
        self.undo.push(step);
        Ok(())
    }

    fn patch(&self, part: &ReportPart, command: &Command) -> Result<PartEdit> {
        let patches = Self::plan(part, command)?;
        let borrowed: Vec<edit::RecordPatch> = patches.iter().map(|(address, fields)| (*address, fields.as_slice())).collect();
        let replacement = edit::patch_records(part, &borrowed)?;
        let edited = patches
            .iter()
            .map(|(address, _)| verify::address_path(part, *address).ok_or_else(|| anyhow!("record not found")))
            .collect::<Result<_>>()?;
        Ok(PartEdit { replacement, edited, rewritten: None })
    }

    fn plan(part: &ReportPart, command: &Command) -> Result<PlannedPatches> {
        let listing = PartListing::of(part);
        let patches = match command {
            Command::Move { objects, .. } => {
                let mut patches = Vec::new();
                for position in objects {
                    let object = movable_object(&listing, &position.name)?;
                    check_bounds(part, &listing, object, position.left, position.top, object.width, object.height)?;
                    let records = object.records.expect("movable objects have records");
                    patches.push((records.position_record, position_fields(position.left, position.top)));
                }
                patches
            }
            Command::Resize { name, left, top, width, height, .. } => {
                let object = movable_object(&listing, name)?;
                check_bounds(part, &listing, object, *left, *top, *width, *height)?;
                let records = object.records.expect("movable objects have records");
                let mut patches = Vec::new();
                if (*left, *top) != (object.left, object.top) {
                    patches.push((records.position_record, position_fields(*left, *top)));
                }
                patches.push((
                    records.name_record,
                    vec![("width", FieldEdit::Int(i64::from(*width))), ("height", FieldEdit::Int(i64::from(*height)))],
                ));
                patches
            }
            Command::SetText { name, run, text, .. } => {
                let object = listing.object(name)?;
                let target = object.text_runs.get(*run).ok_or_else(|| anyhow!("object `{name}` has no editable run {run}"))?;
                if text.contains(['\n', '\r']) {
                    bail!("line breaks cannot be stored in a text run");
                }
                check_string(&target.text, text)?;
                vec![(target.record, vec![("text", FieldEdit::Text(text.clone()))])]
            }
            Command::SetFormula { formula, text, .. } => {
                let target = listing.formula(formula)?;
                check_string(&target.text, text)?;
                vec![(target.record, vec![("text", FieldEdit::Text(text.clone()))])]
            }
            Command::ResizeSection { .. }
            | Command::MoveSection { .. }
            | Command::ShiftSection { .. }
            | Command::AddLine { .. }
            | Command::DeleteLine { .. }
            | Command::SetLineSpacing { .. } => unreachable!("section and line commands are planned in sections.rs and lines.rs"),
        };
        Ok(patches)
    }

    /// Writes the working copy to `output` only if the re-opened output differs from the opened
    /// file in edited records alone; then continues from the saved file with an empty history.
    pub fn save_as(&mut self, output: &Path, replace_existing: bool) -> Result<SaveSummary> {
        let replacements = self.changed_streams()?;
        let edited: Vec<EditedRecord> = self.edited.iter().cloned().collect();
        let expectation = Expectation::EditsOnly(AllowedChanges { edited, rewritten: self.rewritten_runs() });
        let checked_records = Cell::new(0);
        save::write_output(&self.path, &self.original.bytes, &replacements, output, replace_existing, |new_bytes| {
            let after = RptFile::from_bytes(new_bytes.to_vec()).context("the saved report does not re-open")?;
            let comparison = verify::compare(&self.original, &after)?;
            expectation.check(&comparison).context("the saved report failed its check")?;
            let content_changes = comparison.records.iter().filter(|r| r.kind == RecordChangeKind::ContentChanged);
            checked_records.set(content_changes.count());
            Ok(())
        })?;

        let summary = SaveSummary {
            path: output.display().to_string(),
            checked_records: checked_records.get(),
            parts: self.changes(),
        };
        let saved = RptFile::open(output)?;
        *self = EditSession::start(output.to_path_buf(), saved);
        Ok(summary)
    }

    fn rewritten_runs(&self) -> Vec<RewrittenRun> {
        let part_of = |file: &RptFile, stream: &str| file.parts.iter().position(|part| part.stream_path == stream);
        self.rewritten
            .iter()
            .filter_map(|(stream, object)| {
                let before = &self.original.parts[part_of(&self.original, stream)?];
                let after = &self.working.parts[part_of(&self.working, stream)?];
                RewrittenRun::of(before, after, object)
            })
            .collect()
    }

    fn changed_streams(&self) -> Result<Vec<StreamReplacement>> {
        let mut replacements = Vec::new();
        for part in &self.working.parts {
            let bytes = self.working.stream_bytes(&part.stream_path)?;
            if bytes != self.original.stream_bytes(&part.stream_path)? {
                replacements.push(StreamReplacement { stream_path: part.stream_path.clone(), bytes });
            }
        }
        Ok(replacements)
    }

    /// Net differences between the opened file and the working copy, per part.
    pub fn changes(&self) -> Vec<PartChanges> {
        self.original
            .parts
            .iter()
            .zip(&self.working.parts)
            .filter_map(|(before, after)| part_changes(before, after))
            .collect()
    }
}

fn command_part(command: &Command) -> usize {
    match command {
        Command::Move { part, .. }
        | Command::Resize { part, .. }
        | Command::SetText { part, .. }
        | Command::SetFormula { part, .. }
        | Command::ResizeSection { part, .. }
        | Command::MoveSection { part, .. }
        | Command::ShiftSection { part, .. }
        | Command::AddLine { part, .. }
        | Command::DeleteLine { part, .. }
        | Command::SetLineSpacing { part, .. } => *part,
    }
}

fn movable_object<'a>(listing: &'a PartListing, name: &str) -> Result<&'a ObjectInfo> {
    let object = listing.object(name)?;
    if !EditSession::object_is_movable(object) {
        bail!("`{name}` is locked: only text and field objects can be moved or resized");
    }
    Ok(object)
}

fn position_fields(left: i32, top: i32) -> Vec<(&'static str, FieldEdit)> {
    vec![("left", FieldEdit::Int(i64::from(left))), ("top", FieldEdit::Int(i64::from(top)))]
}

fn check_bounds(part: &ReportPart, listing: &PartListing, object: &ObjectInfo, left: i32, top: i32, width: i32, height: i32) -> Result<()> {
    let section_height = listing.sections.get(object.section_index).map(|section| section.height).unwrap_or(0);
    check_placement(part, &object.name, section_height, Bounds { left, top, width, height })
}

/// An object's position and size in twips.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// The editor's placement rule: inside the section and the page width, and at least 15 twips each way.
pub fn check_placement(part: &ReportPart, name: &str, section_height: i32, bounds: Bounds) -> Result<()> {
    let page_width = part.rpt.report().print_options.content_width.0;
    let Bounds { left, top, width, height } = bounds;
    if width < MIN_SIZE_TWIPS || height < MIN_SIZE_TWIPS {
        bail!("`{name}` must be at least {MIN_SIZE_TWIPS} twips wide and high");
    }
    if left < 0 || top < 0 || left + width > page_width || top + height > section_height {
        bail!("`{name}` would leave its section ({page_width} × {section_height} twips)");
    }
    Ok(())
}

fn check_string(old: &str, new: &str) -> Result<()> {
    if new.contains('\0') {
        bail!("the text contains U+0000 (NUL), which a report string cannot store");
    }
    if old.contains('\u{FFFD}') {
        bail!("the stored text is not valid UTF-8, so it cannot be rewritten safely");
    }
    Ok(())
}

fn part_changes(before: &ReportPart, after: &ReportPart) -> Option<PartChanges> {
    let (old, new) = (PartListing::of(before), PartListing::of(after));
    let objects: Vec<ObjectChange> = old
        .objects
        .iter()
        .filter_map(|was| new.objects.iter().find(|now| now.name == was.name).and_then(|now| object_change(was, now)))
        .collect();
    let formulas: Vec<FormulaChange> = old
        .formulas
        .iter()
        .filter_map(|was| {
            let now = new.formulas.iter().find(|now| now.name == was.name)?;
            (now.text != was.text).then(|| FormulaChange { name: was.name.clone(), before: was.text.clone(), after: now.text.clone() })
        })
        .collect();
    let sections: Vec<SectionChange> = old
        .sections
        .iter()
        .filter_map(|was| {
            let now = new.sections.iter().find(|now| now.name == was.name)?;
            let (before, after) = (section_state(&old, &was.name)?, section_state(&new, &now.name)?);
            (before != after).then(|| SectionChange { name: was.name.clone(), kind: was.kind.clone(), before, after })
        })
        .collect();
    let changed = !objects.is_empty() || !formulas.is_empty() || !sections.is_empty();
    changed.then(|| PartChanges { part: before.label.clone(), objects, formulas, sections })
}

fn section_state(listing: &PartListing, name: &str) -> Option<SectionState> {
    let section = listing.sections.iter().find(|section| section.name == name)?;
    let place = listing.sections.iter().filter(|other| other.area == section.area).position(|other| other.name == name)?;
    Some(SectionState { height: section.height, place })
}

fn object_change(was: &ObjectInfo, now: &ObjectInfo) -> Option<ObjectChange> {
    let geometry = |object: &ObjectInfo| Geometry { left: object.left, top: object.top, width: object.width, height: object.height };
    let spacing = |object: &ObjectInfo| {
        let first = object.lines.first()?;
        first.spacing.map(spacing_multiple)
    };
    let same_lines = was.lines.len() == now.lines.len();
    // Run numbers only line up while no line was added or removed.
    let runs: Vec<RunChange> = if same_lines {
        was.text_runs
            .iter()
            .zip(&now.text_runs)
            .enumerate()
            .filter(|(_, (a, b))| a.text != b.text)
            .map(|(index, (a, b))| RunChange { index, before: a.text.clone(), after: b.text.clone() })
            .collect()
    } else {
        Vec::new()
    };
    let (before, after) = (geometry(was), geometry(now));
    let (spacing_before, spacing_after) = (spacing(was), spacing(now));
    let changed = before != after || !runs.is_empty() || !same_lines || spacing_before != spacing_after;
    changed.then(|| ObjectChange {
        name: was.name.clone(),
        before,
        after,
        runs,
        lines_before: was.lines.len(),
        lines_after: now.lines.len(),
        spacing_before,
        spacing_after,
    })
}
