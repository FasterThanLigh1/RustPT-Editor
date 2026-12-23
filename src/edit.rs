//! The edits: each turns an opened file into new bytes for one or more `Contents` streams, plus
//! the change [`verify`](crate::verify) must see for the edit to count as correct.

use anyhow::{Context, Result, anyhow, bail};
use rpt_reader::fields::FieldEdit;
use rpt_reader::raw::RecordTag;
use rpt_reader::Rpt;

use crate::inspect::{ObjectInfo, PartListing, RecordAddress};
use crate::rpt_file::{ReportPart, RptFile, contents_of};
use crate::save::StreamReplacement;
use crate::verify::{self, Comparison};

pub struct PlannedEdit {
    pub replacements: Vec<StreamReplacement>,
    pub expectation: Expectation,
}

/// One edit to one part: its new `Contents` bytes, the records it edits as paths in the part it
/// was planned on, and the text object whose lines it added or removed.
pub struct PartEdit {
    pub replacement: StreamReplacement,
    pub edited: Vec<verify::EditedRecord>,
    pub rewritten: Option<String>,
}

pub enum Expectation {
    RecordsIdentical,
    SingleEdit { stream_path: String, rtype: u16 },
    ScrubOnly,
    EditsOnly(verify::AllowedChanges),
    Structure(crate::structure::StructureCheck),
    /// A section or line edit: only the allowed records change, and the listing shows only the change.
    EditsAndListing { allowed: verify::AllowedChanges, check: crate::structure::StructureCheck },
}

impl Expectation {
    pub fn check(&self, comparison: &Comparison) -> Result<()> {
        match self {
            Expectation::RecordsIdentical => verify::expect_records_identical(comparison),
            Expectation::SingleEdit { stream_path, rtype } => {
                verify::expect_single_edit(comparison, stream_path, *rtype)
            }
            Expectation::ScrubOnly => crate::scrub::expect_scrub_only(comparison),
            Expectation::EditsOnly(allowed) => verify::expect_edits_only(comparison, allowed),
            Expectation::Structure(check) => {
                verify::expect_structure(comparison, &check.stream_path, check.added_records, check.removed_records)
            }
            Expectation::EditsAndListing { allowed, .. } => verify::expect_edits_only(comparison, allowed),
        }
    }

    /// The listing check an add, delete or section edit also has to pass.
    pub fn listing_check(&self) -> Option<&crate::structure::StructureCheck> {
        match self {
            Expectation::Structure(check) | Expectation::EditsAndListing { check, .. } => Some(check),
            _ => None,
        }
    }
}

/// Decodes and re-encodes every `Contents` stream without changing a record.
pub fn roundtrip(file: &RptFile) -> Result<PlannedEdit> {
    let mut replacements = Vec::new();
    for part in &file.parts {
        let reencoded = part.rpt.reencode().with_context(|| format!("stream {}", part.stream_path))?;
        replacements.push(StreamReplacement {
            stream_path: part.stream_path.clone(),
            bytes: contents_of(&reencoded)?,
        });
    }
    Ok(PlannedEdit { replacements, expectation: Expectation::RecordsIdentical })
}

pub fn move_object(file: &RptFile, report: &str, object: &str, left: i64, top: i64) -> Result<PlannedEdit> {
    let part = file.part(report)?;
    let target = editable_object(part, object)?;
    let values = [("left", FieldEdit::Int(left)), ("top", FieldEdit::Int(top))];
    patch_fields(part, target.position_record, &values)
}

pub fn resize_object(file: &RptFile, report: &str, object: &str, width: i64, height: i64) -> Result<PlannedEdit> {
    let part = file.part(report)?;
    let target = editable_object(part, object)?;
    let values = [("width", FieldEdit::Int(width)), ("height", FieldEdit::Int(height))];
    patch_fields(part, target.name_record, &values)
}

pub fn set_text(file: &RptFile, report: &str, object: &str, run: usize, text: &str) -> Result<PlannedEdit> {
    let part = file.part(report)?;
    let listing = PartListing::of(part);
    let found = listing.object(object)?;
    let target = found.text_runs.get(run).ok_or_else(|| no_such_run(found, run))?;
    check_text_edit(&target.text, text)?;
    patch_fields(part, target.record, &[("text", FieldEdit::Text(text.to_string()))])
}

pub fn set_formula(file: &RptFile, report: &str, formula: &str, text: &str) -> Result<PlannedEdit> {
    let part = file.part(report)?;
    let listing = PartListing::of(part);
    let target = listing.formula(formula)?;
    check_text_edit(&target.text, text)?;
    patch_fields(part, target.record, &[("text", FieldEdit::Text(text.to_string()))])
}

fn editable_object(part: &ReportPart, name: &str) -> Result<crate::inspect::ObjectRecords> {
    let listing = PartListing::of(part);
    let found = listing.object(name)?;
    found.records.ok_or_else(|| {
        anyhow!("object `{name}` cannot be edited: its records do not match the decoded layout")
    })
}

fn no_such_run(object: &ObjectInfo, run: usize) -> anyhow::Error {
    match object.text_runs.len() {
        0 => anyhow!("object `{}` has no editable text runs", object.name),
        1 => anyhow!("object `{}` has no run {run}; only run 0 exists", object.name),
        count => anyhow!("object `{}` has no run {run}; choose 0 to {}", object.name, count - 1),
    }
}

/// Strings are stored as UTF-8 ending in a NUL, so a NUL cannot be stored, and stored text that
/// did not decode as UTF-8 cannot be rewritten without risking the characters around it.
fn check_text_edit(old: &str, new: &str) -> Result<()> {
    if new.contains('\0') {
        bail!("the new text contains U+0000 (NUL), which a report string cannot store");
    }
    if old.contains('\u{FFFD}') {
        bail!("the stored text is not valid UTF-8, so it cannot be rewritten safely");
    }
    Ok(())
}

fn patch_fields(part: &ReportPart, record: RecordAddress, values: &[(&str, FieldEdit)]) -> Result<PlannedEdit> {
    let replacement = patch_records(part, &[(record, values)])?;
    Ok(PlannedEdit {
        replacements: vec![replacement],
        expectation: Expectation::SingleEdit { stream_path: part.stream_path.clone(), rtype: record.rtype },
    })
}

/// One record and the fields to write in it.
pub type RecordPatch<'a> = (RecordAddress, &'a [(&'a str, FieldEdit)]);

/// Writes each named field of each record in turn, re-reading the stream between writes so each
/// write is checked by rpt-rs against the record as it then stands.
pub fn patch_records(part: &ReportPart, patches: &[RecordPatch]) -> Result<StreamReplacement> {
    let mut current: Rpt = part.rpt.clone();
    for (record, values) in patches {
        for (field, value) in values.iter() {
            let file_bytes = current
                .patch_record_field(RecordTag(record.rtype), record.nth, field, value)
                .with_context(|| format!("stream {}: cannot set `{field}`", part.stream_path))?;
            current = Rpt::read(file_bytes.as_slice())?;
        }
    }
    Ok(StreamReplacement { stream_path: part.stream_path.clone(), bytes: contents_of(current.original_bytes())? })
}

/// Writes `planned` to `output` only after the re-read output shows exactly the expected change.
pub fn save_edit(
    input: &std::path::Path,
    before: &RptFile,
    planned: &PlannedEdit,
    output: &std::path::Path,
    force: bool,
) -> Result<()> {
    crate::save::write_output(input, &before.bytes, &planned.replacements, output, force, |new_bytes| {
        let after = RptFile::from_bytes(new_bytes.to_vec()).context("the edited output does not re-open")?;
        let comparison = verify::compare(before, &after)?;
        planned.expectation.check(&comparison).context("the edited output failed its check")?;
        if let Some(check) = planned.expectation.listing_check() {
            check.check_listing(before, &after).context("the edited output failed its listing check")?;
        }
        Ok(())
    })
}
