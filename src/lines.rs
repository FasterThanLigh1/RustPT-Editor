//! The lines (paragraphs) of a text object: adding one after another, deleting one, and the line
//! spacing of all of them. Each paragraph is a top-level run from `0x00c0` to its `0x00c1` close
//! inside the object's run, counted by the object's `paragraph_count`.

use anyhow::{Result, anyhow, bail};
use rpt_reader::fields::FieldEdit;
use rpt_reader::raw::RecordNode;

use crate::edit::{PartEdit, PlannedEdit};
use crate::inspect::{ObjectInfo, PartListing, RecordAddress, SINGLE_SPACING, TEXT_RUN, spacing_multiple};
use crate::rpt_file::{ReportPart, RptFile};
use crate::sections::planned;
use crate::structure::{self, ListingChange, Run, addressed, contents, count_field};
use crate::verify::{self, RewrittenRun};

const TEXT_OBJECT: u16 = 0x00a5;
const PARAGRAPH: u16 = 0x00c0;

/// Adds a plain line after line `after` (counted from 0), formatted like that line's first text
/// run (or the object's first one when that line holds only fields).
pub fn add_line(part: &ReportPart, object: &str, after: usize, text: &str) -> Result<PartEdit> {
    if text.is_empty() {
        bail!("a new line needs some text");
    }
    if text.contains(['\n', '\r']) {
        bail!("the text contains a line break; add each line separately");
    }
    if text.contains('\0') {
        bail!("the text contains U+0000 (NUL), which a report string cannot store");
    }
    let listing = PartListing::of(part);
    let info = text_object(&listing, object)?;
    line_in_range(info, after)?;

    let stream = contents(part)?;
    let (roots, logical) = (stream.record_tree(), stream.logical_bytes());
    let object_run = structure::object_run(&roots, logical, object)?;
    let paragraphs = paragraph_runs(&roots, &object_run, info)?;
    let template = &paragraphs[after];
    let text_run = std::iter::once(template)
        .chain(&paragraphs)
        .find_map(|paragraph| first_text_run(&roots, paragraph))
        .ok_or_else(|| anyhow!("`{object}` has no text run to copy formatting from"))?;
    let mut new_line = logical[record_bytes(&roots[template.first])].to_vec();
    new_line.extend_from_slice(&logical[text_run.bytes.clone()]);
    new_line.extend_from_slice(&logical[record_bytes(&roots[template.last])]);
    let at = template.bytes.end;
    let mut new_logical = logical.to_vec();
    new_logical.splice(at..at, new_line.iter().copied());
    let spliced = structure::reencode(part, new_logical)?;

    let patches = {
        let stream = contents(&spliced)?;
        let (roots, logical) = (stream.record_tree(), stream.logical_bytes());
        let records = addressed(&roots);
        let inserted = at..at + new_line.len();
        let (opener, line_count) = opener_and_count(&records, &roots, logical, object)?;
        vec![
            (structure::first_within(&records, &inserted, PARAGRAPH)?, vec![("run_count", FieldEdit::Int(1))]),
            (structure::first_within(&records, &inserted, TEXT_RUN)?, vec![("text", FieldEdit::Text(text.to_string()))]),
            (opener, vec![("paragraph_count", FieldEdit::Int(line_count + 1))]),
        ]
    };
    rewritten(part, &spliced, object, &patches)
}

/// Deletes line `line` (counted from 0) with every run and field in it.
pub fn delete_line(part: &ReportPart, object: &str, line: usize) -> Result<PartEdit> {
    let listing = PartListing::of(part);
    let info = text_object(&listing, object)?;
    line_in_range(info, line)?;
    if info.lines.len() == 1 {
        bail!("`{object}` has only one line; delete the object instead");
    }
    let stream = contents(part)?;
    let (roots, logical) = (stream.record_tree(), stream.logical_bytes());
    let object_run = structure::object_run(&roots, logical, object)?;
    let removed_run = paragraph_runs(&roots, &object_run, info)?.swap_remove(line);
    let mut new_logical = logical.to_vec();
    new_logical.drain(removed_run.bytes);
    let removed = structure::reencode(part, new_logical)?;

    let patches = {
        let stream = contents(&removed)?;
        let (roots, logical) = (stream.record_tree(), stream.logical_bytes());
        let (opener, line_count) = opener_and_count(&addressed(&roots), &roots, logical, object)?;
        vec![(opener, vec![("paragraph_count", FieldEdit::Int(line_count - 1))])]
    };
    rewritten(part, &removed, object, &patches)
}

/// Sets every line of the object to `multiple` times the font's line height.
pub fn set_line_spacing(part: &ReportPart, object: &str, multiple: f64) -> Result<PartEdit> {
    let raw = spacing_raw(multiple)?;
    let listing = PartListing::of(part);
    let info = text_object(&listing, object)?;
    if info.lines.iter().all(|line| line.spacing == Some(raw)) {
        bail!("`{object}` already has a line spacing of {}", spacing_multiple(raw));
    }
    let stream = contents(part)?;
    let (roots, logical) = (stream.record_tree(), stream.logical_bytes());
    let object_run = structure::object_run(&roots, logical, object)?;
    let records = addressed(&roots);
    let mut patches = Vec::new();
    for paragraph in paragraph_runs(&roots, &object_run, info)? {
        let address = structure::address_at(&records, &roots[paragraph.first])?;
        patches.push((address, vec![("line_spacing_type", FieldEdit::Int(0)), ("line_spacing", FieldEdit::Int(raw.into()))]));
    }
    let edited = paths(part, &patches)?;
    Ok(PartEdit { replacement: structure::patch_all(part, &patches)?, edited, rewritten: None })
}

/// A multiple of the line height as a 16.16 value; refused unless it is a positive number.
fn spacing_raw(multiple: f64) -> Result<u32> {
    let raw = (multiple * f64::from(SINGLE_SPACING)).round();
    if !multiple.is_finite() || raw < 1.0 || raw > f64::from(u32::MAX) {
        bail!("the line spacing must be a positive number of lines, such as 1 or 1.5");
    }
    Ok(raw as u32)
}

/// Whether lines can be added to, deleted from and spaced in an object: a text object whose
/// records match its decoded lines.
pub fn lines_editable(info: &ObjectInfo) -> bool {
    let literal_runs: usize = info.lines.iter().map(|line| line.texts.len()).sum();
    info.kind == "Text" && info.records.is_some() && !info.lines.is_empty() && info.text_runs.len() == literal_runs
}

fn text_object<'a>(listing: &'a PartListing, object: &str) -> Result<&'a ObjectInfo> {
    let info = listing.object(object)?;
    if info.kind != "Text" {
        bail!("`{object}` is a {} object; only text objects have lines to edit", info.kind);
    }
    if !lines_editable(info) {
        bail!("`{object}` cannot be edited: its records do not match the decoded layout");
    }
    Ok(info)
}

fn line_in_range(info: &ObjectInfo, line: usize) -> Result<()> {
    if line >= info.lines.len() {
        bail!("`{}` has lines 1 to {}; there is no line {}", info.name, info.lines.len(), line + 1);
    }
    Ok(())
}

/// The object's paragraph runs, checked against the decoded lines.
fn paragraph_runs(roots: &[RecordNode], object_run: &Run, info: &ObjectInfo) -> Result<Vec<Run>> {
    let mut paragraphs = Vec::new();
    let mut index = object_run.first;
    while index <= object_run.last {
        if roots[index].rtype == PARAGRAPH {
            let last = structure::closing(roots, index)?;
            paragraphs.push(Run::new(roots, index, last));
            index = last;
        }
        index += 1;
    }
    if paragraphs.len() != info.lines.len() || paragraphs.iter().any(|paragraph| paragraph.last > object_run.last) {
        bail!("`{}` cannot be edited: its paragraph records do not match its {} lines", info.name, info.lines.len());
    }
    Ok(paragraphs)
}

fn first_text_run(roots: &[RecordNode], paragraph: &Run) -> Option<Run> {
    let first = (paragraph.first..paragraph.last).find(|&index| roots[index].rtype == TEXT_RUN)?;
    let last = structure::closing(roots, first).ok().filter(|&last| last < paragraph.last)?;
    Some(Run::new(roots, first, last))
}

fn record_bytes(node: &RecordNode) -> std::ops::Range<usize> {
    node.offset..node.content_end
}

fn opener_and_count(records: &[(RecordAddress, &RecordNode)], roots: &[RecordNode], logical: &[u8], object: &str) -> Result<(RecordAddress, i64)> {
    let opener = roots
        .iter()
        .find(|root| root.rtype == TEXT_OBJECT && structure::object_name(root, logical).as_deref() == Some(object))
        .ok_or_else(|| anyhow!("`{object}` lost its text object record"))?;
    Ok((structure::address_at(records, opener)?, count_field(opener, logical, "paragraph_count")?))
}

type Patches = Vec<(RecordAddress, Vec<(&'static str, FieldEdit)>)>;

fn paths(part: &ReportPart, patches: &Patches) -> Result<Vec<verify::EditedRecord>> {
    patches
        .iter()
        .map(|(address, _)| verify::address_path(part, *address).ok_or_else(|| anyhow!("record {:#06x} #{} not found", address.rtype, address.nth)))
        .collect()
}

/// The patched splice, with the object's opener as the edited record and its run as rewritten.
fn rewritten(part: &ReportPart, spliced: &ReportPart, object: &str, patches: &Patches) -> Result<PartEdit> {
    let opener = patches.last().map(|(address, _)| *address).expect("the opener is patched last");
    let edited = paths(spliced, &vec![(opener, Vec::new())])?;
    let replacement = structure::patch_all(spliced, patches)?;
    Ok(PartEdit { replacement, edited: verify::paths_in_before(part, spliced, edited), rewritten: Some(object.to_string()) })
}

fn rewritten_runs(before: &ReportPart, after: &ReportPart, edit: &PartEdit) -> Vec<RewrittenRun> {
    edit.rewritten.iter().filter_map(|object| RewrittenRun::of(before, after, object)).collect()
}

/// A CLI line edit, checked against the re-read output like the section edits.
fn plan(file: &RptFile, report: &str, listing: ListingChange, edit: impl FnOnce(&ReportPart) -> Result<PartEdit>) -> Result<PlannedEdit> {
    let part = file.part(report)?;
    let edit = edit(part)?;
    let after = RptFile::from_bytes(crate::save::replace_streams(&file.bytes, std::slice::from_ref(&edit.replacement))?)?;
    let rewritten = rewritten_runs(part, after.part(report)?, &edit);
    Ok(planned(part, edit, rewritten, listing))
}

pub fn plan_add_line(file: &RptFile, report: &str, object: &str, after: usize, text: &str) -> Result<PlannedEdit> {
    let listing = ListingChange::LineAdded { object: object.to_string(), after, text: text.to_string() };
    plan(file, report, listing, |part| add_line(part, object, after, text))
}

pub fn plan_delete_line(file: &RptFile, report: &str, object: &str, line: usize) -> Result<PlannedEdit> {
    let listing = ListingChange::LineDeleted { object: object.to_string(), line };
    plan(file, report, listing, |part| delete_line(part, object, line))
}

pub fn plan_line_spacing(file: &RptFile, report: &str, object: &str, multiple: f64) -> Result<PlannedEdit> {
    let listing = ListingChange::LineSpacingSet { object: object.to_string(), raw: spacing_raw(multiple)? };
    plan(file, report, listing, |part| set_line_spacing(part, object, multiple))
}
