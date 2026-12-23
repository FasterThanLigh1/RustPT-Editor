//! Section edits: a section's height, its place within its area, and a vertical shift of everything
//! in it (design.md D1–D3). The CLI and the editing session share these.

use std::fmt;

use anyhow::{Result, anyhow, bail};
use rpt_reader::fields::FieldEdit;
use rpt_reader::raw::RecordNode;

use crate::edit::{Expectation, PlannedEdit};
use crate::inspect::{ObjectInfo, PartListing, RecordAddress, SectionInfo};
use crate::rpt_file::{ReportPart, RptFile};
use crate::save::StreamReplacement;
use crate::structure::{
    self, DRAWING_OBJECT, ListingChange, StructureCheck, addressed, contents, count_field, find_section,
};
use crate::verify::{self, EditedRecord};

/// Where a moved section goes, next to another section of the same area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Before(String),
    After(String),
}

impl Place {
    pub fn target(&self) -> &str {
        match self {
            Place::Before(target) | Place::After(target) => target,
        }
    }

    /// Moves `section` in a list of section names.
    pub fn apply(&self, names: &mut Vec<String>, section: &str) -> Result<()> {
        let from = names.iter().position(|name| name == section).ok_or_else(|| anyhow!("`{section}` is not listed"))?;
        let moved = names.remove(from);
        let target = names.iter().position(|name| name == self.target()).ok_or_else(|| anyhow!("`{}` is not listed", self.target()))?;
        let at = match self {
            Place::Before(_) => target,
            Place::After(_) => target + 1,
        };
        names.insert(at, moved);
        Ok(())
    }
}

impl fmt::Display for Place {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Place::Before(target) => write!(formatter, "before {target}"),
            Place::After(target) => write!(formatter, "after {target}"),
        }
    }
}

/// The heights a section may take, in twips.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeightLimits {
    /// The bottom of the lowest object, or of a line or box that ends in the section.
    pub lowest: i32,
    /// For page headers and footers: what the printable page height leaves after the other ones.
    pub highest: Option<i32>,
}

impl HeightLimits {
    pub fn check(&self, section: &str, height: i32) -> Result<()> {
        if height < 0 {
            bail!("a section height cannot be negative");
        }
        if height < self.lowest {
            bail!("`{section}` must be at least {} twips high to hold its objects", self.lowest);
        }
        if let Some(highest) = self.highest.filter(|&highest| height > highest) {
            bail!("page headers and footers together cannot be taller than the printable page; `{section}` can be at most {highest} twips high");
        }
        Ok(())
    }
}

pub fn height_limits(part: &ReportPart, listing: &PartListing, section: &str) -> Result<HeightLimits> {
    let info = section_info(listing, section)?;
    Ok(HeightLimits { lowest: lowest_height(listing, section), highest: page_budget(part, listing, info) })
}

fn lowest_height(listing: &PartListing, section: &str) -> i32 {
    let own_bottoms = listing.objects.iter().filter(|object| object.section == section).map(|object| {
        // A line or box that continues into a later section only needs room for its start here.
        let continues_below = object.end_section.as_deref().is_some_and(|end| end != section);
        if continues_below { object.top } else { object.top + object.height }
    });
    let ending_here = listing
        .objects
        .iter()
        .filter(|object| object.end_section.as_deref() == Some(section))
        .filter_map(|object| object.end_bottom);
    own_bottoms.chain(ending_here).max().unwrap_or(0).max(0)
}

fn page_budget(part: &ReportPart, listing: &PartListing, info: &SectionInfo) -> Option<i32> {
    let is_page_band = |kind: &str| kind == "PageHeader" || kind == "PageFooter";
    let printable = part.rpt.report().print_options.content_height.0;
    if !is_page_band(&info.kind) || printable <= 0 {
        return None;
    }
    let others: i32 = listing
        .sections
        .iter()
        .filter(|other| is_page_band(&other.kind) && other.name != info.name)
        .map(|other| other.height)
        .sum();
    Some(printable - others)
}

fn section_info<'a>(listing: &'a PartListing, name: &str) -> Result<&'a SectionInfo> {
    listing.sections.iter().find(|section| section.name == name).ok_or_else(|| {
        let choices: Vec<&str> = listing.sections.iter().map(|section| section.name.as_str()).collect();
        anyhow!("no section named `{name}`; choose one of: {}", choices.join(", "))
    })
}

/// A section edit for one part: its new `Contents` bytes, and the records it edits as paths in
/// the part it was planned on.
pub struct SectionEdit {
    pub replacement: StreamReplacement,
    pub edited: Vec<EditedRecord>,
}

type Patches = Vec<(RecordAddress, Vec<(&'static str, FieldEdit)>)>;

pub fn resize(part: &ReportPart, section: &str, height: i32) -> Result<SectionEdit> {
    let listing = PartListing::of(part);
    height_limits(part, &listing, section)?.check(section, height)?;
    let stream = contents(part)?;
    let roots = stream.record_tree();
    let (address, _) = find_section(&addressed(&roots), stream.logical_bytes(), section)?;
    patched(part, vec![(address, vec![("height", FieldEdit::Int(height.into()))])])
}

pub fn shift(part: &ReportPart, section: &str, dy: i32) -> Result<SectionEdit> {
    let listing = PartListing::of(part);
    let height = section_info(&listing, section)?.height;
    let objects: Vec<&ObjectInfo> = listing.objects.iter().filter(|object| object.section == section).collect();
    if objects.is_empty() {
        bail!("`{section}` has no objects to shift");
    }
    if dy == 0 {
        bail!("a shift of 0 twips changes nothing");
    }
    for object in &objects {
        if object.records.is_none() {
            bail!("`{}` cannot be shifted: its records do not match the decoded layout", object.name);
        }
        if let Some(end) = object.end_section.as_deref().filter(|&end| end != section) {
            bail!("`{}` ends in section `{end}`; shifting only its start would bend it", object.name);
        }
    }
    let highest_top = objects.iter().map(|object| object.top).min().unwrap_or(0);
    let lowest_bottom = objects.iter().map(|object| (object.top + object.height).max(object.end_bottom.unwrap_or(0))).max().unwrap_or(0);
    if highest_top + dy < 0 {
        bail!("`{section}` can shift up by at most {highest_top} twips");
    }
    if lowest_bottom + dy > height {
        bail!("`{section}` can shift down by at most {} twips", (height - lowest_bottom).max(0));
    }

    let stream = contents(part)?;
    let roots = stream.record_tree();
    let records = addressed(&roots);
    let mut patches: Patches = Vec::new();
    for object in objects {
        let position = object.records.expect("checked above").position_record;
        patches.push((position, vec![("top", FieldEdit::Int((object.top + dy).into()))]));
        if let Some(bottom) = object.end_bottom {
            let drawing = drawing_object(&records, stream.logical_bytes(), &object.name)?;
            patches.push((drawing, vec![("bottom", FieldEdit::Int((bottom + dy).into()))]));
        }
    }
    patched(part, patches)
}

fn drawing_object(records: &[(RecordAddress, &RecordNode)], logical: &[u8], name: &str) -> Result<RecordAddress> {
    records
        .iter()
        .find(|(address, node)| address.rtype == DRAWING_OBJECT && structure::object_name(node, logical).as_deref() == Some(name))
        .map(|(address, _)| *address)
        .ok_or_else(|| anyhow!("`{name}` has no drawing record"))
}

/// Moves a section's whole run next to another section of the same area, renumbers the area's
/// section codes, and keeps every line and box ending in the same named section (design.md D2).
pub fn move_to(part: &ReportPart, section: &str, place: &Place) -> Result<SectionEdit> {
    let listing = PartListing::of(part);
    let target = place.target();
    let moving_info = section_info(&listing, section)?;
    let target_info = section_info(&listing, target)?;
    if target == section {
        bail!("a section cannot be placed next to itself");
    }
    if target_info.area != moving_info.area {
        let neighbours: Vec<&str> = listing
            .sections
            .iter()
            .filter(|other| other.area == moving_info.area && other.name != section)
            .map(|other| other.name.as_str())
            .collect();
        bail!("`{target}` is in another area; place `{section}` before or after one of: {}", neighbours.join(", "));
    }

    let stream = contents(part)?;
    let (roots, logical) = (stream.record_tree(), stream.logical_bytes());
    let moving = structure::section_run(&roots, logical, section)?;
    let anchor = structure::section_run(&roots, logical, target)?;
    structure::area_section_codes(&roots, logical, moving.area)?;
    let area_offset = roots[moving.area].offset;
    let mut new_logical = logical.to_vec();
    let run_bytes: Vec<u8> = new_logical.drain(moving.run.bytes.clone()).collect();
    let anchor_at = match place {
        Place::Before(_) => anchor.run.bytes.start,
        Place::After(_) => anchor.run.bytes.end,
    };
    let at = if moving.run.bytes.start < anchor_at { anchor_at - run_bytes.len() } else { anchor_at };
    new_logical.splice(at..at, run_bytes);
    if new_logical == logical {
        bail!("`{section}` is already {place}");
    }

    let mut current = structure::reencode(part, new_logical)?;
    for (address, code) in codes_to_renumber(&current, area_offset)? {
        current = structure::set_section_code(&current, address, code)?;
    }
    let (patches, mut edited) = remap_line_ends(&listing, &current)?;
    {
        let stream = contents(&current)?;
        let roots = stream.record_tree();
        let area = structure::root_index_at(&roots, area_offset)?;
        for code in structure::section_codes(&roots, area)? {
            edited.push(top_level(&current, &roots, code - 1));
            edited.push(top_level(&current, &roots, code));
        }
    }
    let replacement = structure::patch_all(&current, &patches)?;
    Ok(SectionEdit { replacement, edited: verify::paths_in_before(part, &current, edited) })
}

/// The section codes of the area at `area_offset` that no longer hold their place in the area.
fn codes_to_renumber(part: &ReportPart, area_offset: usize) -> Result<Vec<(RecordAddress, u16)>> {
    let stream = contents(part)?;
    let (roots, logical) = (stream.record_tree(), stream.logical_bytes());
    let records = addressed(&roots);
    let codes = structure::section_codes(&roots, structure::root_index_at(&roots, area_offset)?)?;
    let mut renumbered = Vec::new();
    for (position, &code_root) in codes.iter().enumerate() {
        let code = u16::try_from(position)?;
        let stored: Vec<u8> = roots[code_root].runs(logical).flatten().collect();
        if stored != code.to_be_bytes() {
            renumbered.push((structure::address_at(&records, &roots[code_root])?, code));
        }
    }
    Ok(renumbered)
}

/// The `end_section_index` patches that keep each line and box ending in the section it ended in
/// before the move, and the edited records they touch, as paths in `moved`.
fn remap_line_ends(before: &PartListing, moved: &ReportPart) -> Result<(Patches, Vec<EditedRecord>)> {
    let after = PartListing::of(moved);
    let layout_index = |name: &str| after.sections.iter().position(|section| section.name == name);
    let stream = contents(moved)?;
    let (roots, logical) = (stream.record_tree(), stream.logical_bytes());
    let records = addressed(&roots);
    let mut patches: Patches = Vec::new();
    for object in &before.objects {
        let Some(end) = object.end_section.as_deref() else {
            continue;
        };
        let (Some(start_index), Some(end_index)) = (layout_index(&object.section), layout_index(end)) else {
            bail!("`{}` refers to a section that is no longer listed", object.name);
        };
        if end_index < start_index {
            bail!("`{}` would end in `{end}`, above the section it starts in", object.name);
        }
        let address = drawing_object(&records, logical, &object.name)?;
        let stored = count_field(structure::record_at(&records, address)?, logical, "end_section_index")?;
        if stored != i64::try_from(end_index)? {
            patches.push((address, vec![("end_section_index", FieldEdit::Int(i64::try_from(end_index)?))]));
        }
    }
    let edited = paths(moved, &patches)?;
    Ok((patches, edited))
}

fn top_level(part: &ReportPart, roots: &[RecordNode], index: usize) -> EditedRecord {
    EditedRecord { stream_path: part.stream_path.clone(), path: vec![(index, roots[index].rtype)] }
}

fn paths(part: &ReportPart, patches: &Patches) -> Result<Vec<EditedRecord>> {
    patches
        .iter()
        .map(|(address, _)| verify::address_path(part, *address).ok_or_else(|| anyhow!("record {:#06x} #{} not found", address.rtype, address.nth)))
        .collect()
}

fn patched(part: &ReportPart, patches: Patches) -> Result<SectionEdit> {
    let edited = paths(part, &patches)?;
    Ok(SectionEdit { replacement: structure::patch_all(part, &patches)?, edited })
}

/// A CLI section edit: the session's edit, checked like the other structure edits (design.md D7).
fn planned(part: &ReportPart, edit: SectionEdit, listing: ListingChange) -> PlannedEdit {
    PlannedEdit {
        replacements: vec![edit.replacement],
        expectation: Expectation::Sections {
            edited: edit.edited,
            check: StructureCheck { stream_path: part.stream_path.clone(), added_records: 0, removed_records: 0, listing },
        },
    }
}

pub fn plan_resize(file: &RptFile, report: &str, section: &str, height: i32) -> Result<PlannedEdit> {
    let part = file.part(report)?;
    let listing = ListingChange::SectionResized { section: section.to_string(), height };
    Ok(planned(part, resize(part, section, height)?, listing))
}

pub fn plan_shift(file: &RptFile, report: &str, section: &str, dy: i32) -> Result<PlannedEdit> {
    let part = file.part(report)?;
    let listing = ListingChange::SectionShifted { section: section.to_string(), dy };
    Ok(planned(part, shift(part, section, dy)?, listing))
}

pub fn plan_move(file: &RptFile, report: &str, section: &str, place: &Place) -> Result<PlannedEdit> {
    let part = file.part(report)?;
    let listing = ListingChange::SectionMoved { section: section.to_string(), place: place.clone() };
    Ok(planned(part, move_to(part, section, place)?, listing))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn fixture(name: &str) -> RptFile {
        RptFile::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/public").join(name)).unwrap()
    }

    #[test]
    fn lowest_height_counts_line_ends_but_not_lines_that_continue_below() {
        let file = fixture("Top5USAsubCanada.rpt");
        let part = &file.parts[0];
        let listing = PartListing::of(part);
        // Text2 ends at 1630; Box2 starts at 1320 and continues into TSection6, so its 2622 does not count.
        assert_eq!(height_limits(part, &listing, "TSection4").unwrap().lowest, 1630);
        assert!(height_limits(part, &listing, "TSection6").unwrap().lowest >= 72);
        // Box1 spans 72..468 inside the page footer.
        assert_eq!(height_limits(part, &listing, "TSection2").unwrap().lowest, 468);
    }

    #[test]
    fn page_bands_share_the_printable_height() {
        let file = fixture("Top5USAsubCanada.rpt");
        let part = &file.parts[0];
        let listing = PartListing::of(part);
        let printable = part.rpt.report().print_options.content_height.0;
        assert!(printable > 0);
        // TSection1 is the page header (751), TSection2 the page footer.
        let footer = height_limits(part, &listing, "TSection2").unwrap();
        assert_eq!(footer.highest, Some(printable - 751));
        assert_eq!(height_limits(part, &listing, "TSection3").unwrap().highest, None);
        assert!(footer.check("TSection2", printable - 751).is_ok());
        assert!(footer.check("TSection2", printable - 750).is_err());
        assert!(footer.check("TSection2", 467).is_err());
        assert!(footer.check("TSection2", -1).is_err());
    }

    #[test]
    fn place_moves_a_name_before_or_after_another() {
        let mut names: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        Place::Before("a".into()).apply(&mut names, "c").unwrap();
        assert_eq!(names, ["c", "a", "b"]);
        Place::After("b".into()).apply(&mut names, "c").unwrap();
        assert_eq!(names, ["a", "b", "c"]);
    }
}
