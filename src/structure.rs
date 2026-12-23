//! Adding and deleting whole objects and sections by splicing top-level record runs (design.md D2–D6).

use std::ops::Range;

use anyhow::{Context, Result, anyhow, bail};
use rpt_reader::fields::{self, FieldEdit, FieldValue};
use rpt_reader::model::{FieldDef, FieldKindData, FieldValueType};
use rpt_reader::raw::{Dialect, RecordNode, RecordStream, RecordTag};
use rpt_reader::{EditPolicy, Rpt, StreamId};

use crate::edit::{Expectation, PlannedEdit, RecordPatch, patch_records};
use crate::inspect::{self, LineInfo, OBJECT_NAME, OBJECT_POSITION, ObjectInfo, PartListing, RecordAddress, TypeCounter};
use crate::rpt_file::{ReportPart, RptFile, describe_open_error};
use crate::save::StreamReplacement;
use crate::sections::Place;
use crate::session::{Bounds, MIN_SIZE_TWIPS, check_placement};

const AREA: u16 = 0x008a;
const AREA_CLOSE: u16 = 0x008b;
pub(crate) const SECTION: u16 = 0x008c;
/// A section's index within its area, a big-endian u16 with no field table.
const SECTION_CODE: u16 = 0x009d;
const SECTION_FORMAT: u16 = 0x00ff;
pub(crate) const DRAWING_OBJECT: u16 = 0x00a9;
const TEXT_OBJECT: u16 = 0x00a5;
const FIELD_OBJECT: u16 = 0x009f;
const LINE: u16 = 0x00aa;
const BOX: u16 = 0x00ac;
const OBJECT_OPENERS: [u16; 4] = [TEXT_OBJECT, FIELD_OBJECT, LINE, BOX];
const EMBEDDED_FIELD: u16 = 0x00c4;
const FIELD_HEADING_LINK: u16 = 0x0166;
/// The field pool of database fields in a field reference's `(pool, index)` handle.
const DATABASE_POOL: u32 = 0;

/// Consecutive top-level records `first..=last` and the bytes they cover in the logical stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub first: usize,
    pub last: usize,
    pub bytes: Range<usize>,
}

impl Run {
    pub(crate) fn new(roots: &[RecordNode], first: usize, last: usize) -> Run {
        Run { first, last, bytes: roots[first].offset..roots[last].content_end }
    }

    pub fn record_count(&self) -> usize {
        self.last - self.first + 1
    }
}

/// A section's band record through its band close, and the area that holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionRun {
    pub run: Run,
    pub area: usize,
}

/// The run of a text, field, line or box object, from its opening record to the `T + 1` close.
pub fn object_run(roots: &[RecordNode], logical: &[u8], name: &str) -> Result<Run> {
    let first = roots
        .iter()
        .position(|root| OBJECT_OPENERS.contains(&root.rtype) && object_name(root, logical).as_deref() == Some(name))
        .ok_or_else(|| anyhow!("`{name}` is not a text, field, line or box object"))?;
    Ok(Run::new(roots, first, closing(roots, first)?))
}

pub fn section_run(roots: &[RecordNode], logical: &[u8], name: &str) -> Result<SectionRun> {
    let first = roots
        .iter()
        .position(|root| is_band(root.rtype) && section_record(root).is_some_and(|section| section_name(section, logical) == name))
        .ok_or_else(|| anyhow!("no section named `{name}` in the layout records"))?;
    let area = roots[..first]
        .iter()
        .rposition(|root| root.rtype == AREA)
        .ok_or_else(|| anyhow!("section `{name}` has no area record before it"))?;
    Ok(SectionRun { run: Run::new(roots, first, closing(roots, first)?), area })
}

/// Band records use the odd codes from report header (`0x8d`) to group footer (`0x99`).
fn is_band(rtype: u16) -> bool {
    (0x008d..=0x0099).contains(&rtype) && rtype % 2 == 1
}

/// Every section's run in storage order, with the section's name and the root index of its area.
pub(crate) fn section_runs(roots: &[RecordNode], logical: &[u8]) -> Vec<(String, SectionRun)> {
    let mut runs = Vec::new();
    let mut area = None;
    let mut index = 0;
    while index < roots.len() {
        let root = &roots[index];
        if root.rtype == AREA {
            area = Some(index);
        }
        let section = section_record(root).filter(|_| is_band(root.rtype));
        if let (Some(section), Some(area), Ok(last)) = (section, area, closing(roots, index)) {
            runs.push((section_name(section, logical), SectionRun { run: Run::new(roots, index, last), area }));
            index = last + 1;
            continue;
        }
        index += 1;
    }
    runs
}

pub(crate) fn closing(roots: &[RecordNode], first: usize) -> Result<usize> {
    let close = roots[first].rtype + 1;
    (first + 1..roots.len())
        .find(|&index| roots[index].rtype == close)
        .ok_or_else(|| anyhow!("record {:#06x} has no closing {close:#06x} record", roots[first].rtype))
}

pub(crate) fn section_record(band: &RecordNode) -> Option<&RecordNode> {
    band.children.iter().find(|child| child.rtype == SECTION)
}

pub(crate) fn section_name(section: &RecordNode, logical: &[u8]) -> String {
    inspect::text_field(section, logical, "name").unwrap_or_default()
}

pub(crate) fn object_name(root: &RecordNode, logical: &[u8]) -> Option<String> {
    let mut found = None;
    root.walk(&mut |node| {
        if found.is_none() && node.rtype == OBJECT_NAME {
            found = inspect::text_field(node, logical, "name");
        }
    });
    found
}

/// Every record of the part in pre-order, with the address `patch_records` uses for it.
pub(crate) fn addressed(roots: &[RecordNode]) -> Vec<(RecordAddress, &RecordNode)> {
    let mut counter = TypeCounter::default();
    let mut records = Vec::new();
    for root in roots {
        root.walk(&mut |node| records.push((counter.next(node.rtype), node)));
    }
    records
}

pub(crate) fn first_within(records: &[(RecordAddress, &RecordNode)], bytes: &Range<usize>, rtype: u16) -> Result<RecordAddress> {
    records
        .iter()
        .find(|(address, node)| address.rtype == rtype && bytes.contains(&node.offset))
        .map(|(address, _)| *address)
        .ok_or_else(|| anyhow!("the copied run has no {rtype:#06x} record"))
}

pub(crate) fn find_section<'a>(records: &[(RecordAddress, &'a RecordNode)], logical: &[u8], name: &str) -> Result<(RecordAddress, &'a RecordNode)> {
    records
        .iter()
        .find(|(address, node)| address.rtype == SECTION && section_name(node, logical) == name)
        .copied()
        .ok_or_else(|| anyhow!("no section record named `{name}`"))
}

pub(crate) fn count_field(node: &RecordNode, logical: &[u8], field: &str) -> Result<i64> {
    inspect::int_field(node, logical, field)
        .map(i64::from)
        .ok_or_else(|| anyhow!("record {:#06x} has no readable `{field}`", node.rtype))
}

pub(crate) fn contents(part: &ReportPart) -> Result<&RecordStream> {
    part.rpt.stream(&StreamId::Contents).ok_or_else(|| anyhow!("stream {} has no Contents", part.stream_path))
}

/// The part re-encoded from new logical bytes; refused unless they decode back unchanged (D3).
pub(crate) fn reencode(part: &ReportPart, new_logical: Vec<u8>) -> Result<ReportPart> {
    let file_bytes = part
        .rpt
        .reencode_contents(&new_logical)
        .with_context(|| format!("stream {}: cannot re-encode", part.stream_path))?;
    let rpt = Rpt::read(file_bytes.as_slice()).map_err(describe_open_error)?;
    let decodes_back = rpt.stream(&StreamId::Contents).is_some_and(|stream| stream.logical_bytes() == new_logical.as_slice());
    if !decodes_back {
        bail!("stream {}: the re-encoded stream does not decode to the spliced bytes", part.stream_path);
    }
    Ok(ReportPart {
        label: part.label.clone(),
        stream_path: part.stream_path.clone(),
        subdocument_index: part.subdocument_index,
        rpt,
    })
}

fn insert_bytes(part: &ReportPart, at: usize, inserted: &[u8]) -> Result<ReportPart> {
    let mut new_logical = contents(part)?.logical_bytes().to_vec();
    new_logical.splice(at..at, inserted.iter().copied());
    reencode(part, new_logical)
}

pub(crate) fn patch_all(part: &ReportPart, patches: &[(RecordAddress, Vec<(&str, FieldEdit)>)]) -> Result<StreamReplacement> {
    let borrowed: Vec<RecordPatch> = patches.iter().map(|(address, values)| (*address, values.as_slice())).collect();
    patch_records(part, &borrowed)
}

/// What a new object gets once its template run is copied into the section.
struct NewObject<'a> {
    section: &'a str,
    template: Range<usize>,
    name: &'a str,
    bounds: Bounds,
    text: Option<&'a str>,
    /// A database field's `table.field` name and its index among the part's database fields.
    data_source: Option<(&'a str, u16)>,
}

/// Copies the template run just before the section's band close, then sets the copy's fields and
/// adds one to the section's object count (D3, D4).
fn insert_object(part: &ReportPart, object: &NewObject) -> Result<StreamReplacement> {
    let (at, template) = {
        let stream = contents(part)?;
        let roots = stream.record_tree();
        let section = section_run(&roots, stream.logical_bytes(), object.section)?;
        (roots[section.run.last].offset, stream.logical_bytes()[object.template.clone()].to_vec())
    };
    let spliced = insert_bytes(part, at, &template)?;
    let stream = contents(&spliced)?;
    let logical = stream.logical_bytes();
    let roots = stream.record_tree();
    let records = addressed(&roots);
    let copied = at..at + object.template.len();
    let (section_address, section_node) = find_section(&records, logical, object.section)?;
    let object_count = count_field(section_node, logical, "object_count")?;
    let bounds = object.bounds;
    let mut patches = vec![
        (
            first_within(&records, &copied, OBJECT_NAME)?,
            vec![
                ("name", FieldEdit::Text(object.name.to_string())),
                ("width", FieldEdit::Int(bounds.width.into())),
                ("height", FieldEdit::Int(bounds.height.into())),
            ],
        ),
        (
            first_within(&records, &copied, OBJECT_POSITION)?,
            vec![("left", FieldEdit::Int(bounds.left.into())), ("top", FieldEdit::Int(bounds.top.into()))],
        ),
        (section_address, vec![("object_count", FieldEdit::Int(object_count + 1))]),
    ];
    if let Some(text) = object.text {
        patches.push((first_within(&records, &copied, inspect::TEXT_RUN)?, vec![("text", FieldEdit::Text(text.to_string()))]));
    }
    let Some((field, index)) = object.data_source else {
        return patch_all(&spliced, &patches);
    };
    let field_record = first_within(&records, &copied, FIELD_OBJECT)?;
    patches.push((field_record, vec![("field_index", FieldEdit::Int(index.into()))]));
    let bound = set_data_source(&spliced, field_record, field, index)?;
    patch_all(&bound, &patches)
}

/// Rewrites a field object's `data_source` reference to `(field, database pool, index)`.
///
/// shortcut: `FieldEdit` cannot write a field reference, so this replaces its bytes, found through
/// the record's field table, and reads the result back; switch to a field edit if rpt-rs adds one.
fn set_data_source(part: &ReportPart, field_record: RecordAddress, field: &str, index: u16) -> Result<ReportPart> {
    let stream = contents(part)?;
    let logical = stream.logical_bytes();
    let roots = stream.record_tree();
    let records = addressed(&roots);
    let node = record_at(&records, field_record)?;
    let read = fields::field(node, logical, Dialect::Contents, "data_source")?;
    let FieldValue::FieldRef { name: stored_name, kind: DATABASE_POOL, .. } = &read.value else {
        bail!("the template field object is not bound to a database field");
    };
    let joined: Vec<u8> = node.runs(logical).flatten().collect();
    let stored = &joined[read.joined.start..read.joined.end];
    let (stored_string, handle) = stored.split_at(stored.len() - 3);
    let mut replacement = encode_like(stored_string, stored_name, field)?;
    replacement.push(handle[0]);
    replacement.extend(index.to_be_bytes());
    let file_bytes = part.rpt.patch_record_bytes_resize_with(
        RecordTag(FIELD_OBJECT),
        field_record.nth,
        read.joined.start..read.joined.end,
        &replacement,
        EditPolicy::Forced,
    )?;
    let bound = ReportPart {
        label: part.label.clone(),
        stream_path: part.stream_path.clone(),
        subdocument_index: part.subdocument_index,
        rpt: Rpt::read(file_bytes.as_slice()).map_err(describe_open_error)?,
    };
    let expected = FieldValue::FieldRef { name: field.to_string(), kind: DATABASE_POOL, index: Some(index) };
    if data_source_of(&bound, field_record)? != expected {
        bail!("the new field object's data source does not read back as `{field}`");
    }
    Ok(bound)
}

/// `text` in the same string form as `stored`, which holds `stored_text`: either NUL-terminated or
/// with a big-endian u32 length (counting the NUL) in front.
fn encode_like(stored: &[u8], stored_text: &str, text: &str) -> Result<Vec<u8>> {
    let mut block = text.as_bytes().to_vec();
    block.push(0);
    if stored.len() == stored_text.len() + 1 {
        return Ok(block);
    }
    if stored.len() == stored_text.len() + 5 {
        let mut prefixed = (block.len() as u32).to_be_bytes().to_vec();
        prefixed.extend(block);
        return Ok(prefixed);
    }
    bail!("the template's data source is stored in a string form this tool does not know")
}

pub(crate) fn record_at<'a>(records: &[(RecordAddress, &'a RecordNode)], address: RecordAddress) -> Result<&'a RecordNode> {
    records
        .iter()
        .find(|(candidate, _)| *candidate == address)
        .map(|(_, node)| *node)
        .ok_or_else(|| anyhow!("record {:#06x} #{} is missing", address.rtype, address.nth))
}

fn data_source_of(part: &ReportPart, field_record: RecordAddress) -> Result<FieldValue> {
    let stream = contents(part)?;
    let roots = stream.record_tree();
    let records = addressed(&roots);
    let node = record_at(&records, field_record)?;
    Ok(fields::field(node, stream.logical_bytes(), Dialect::Contents, "data_source")?.value)
}

/// A new name: `requested` when it is non-empty and unused in the part, else `<base><N>` with the
/// lowest free N.
fn pick_name(listing: &PartListing, requested: Option<&str>, base: &str) -> Result<String> {
    let used = |candidate: &str| {
        listing.objects.iter().any(|object| object.name == candidate) || listing.sections.iter().any(|section| section.name == candidate)
    };
    match requested {
        Some(name) if name.trim().is_empty() => bail!("--name must not be empty"),
        Some(name) if used(name) => bail!("the name `{name}` is already used in this report"),
        Some(name) => Ok(name.to_string()),
        None => Ok((1..).map(|n| format!("{base}{n}")).find(|candidate| !used(candidate)).expect("an unused name")),
    }
}

fn section_height(listing: &PartListing, name: &str) -> Result<i32> {
    listing.sections.iter().find(|section| section.name == name).map(|section| section.height).ok_or_else(|| {
        let choices: Vec<&str> = listing.sections.iter().map(|section| section.name.as_str()).collect();
        anyhow!("no section named `{name}`; choose one of: {}", choices.join(", "))
    })
}

/// Copies a text object into its own section at a new position (step 1).
pub fn duplicate(file: &RptFile, report: &str, object: &str, left: i32, top: i32, name: Option<&str>) -> Result<PlannedEdit> {
    let part = file.part(report)?;
    let listing = PartListing::of(part);
    let source = listing.object(object)?;
    match source.kind {
        "Text" => {}
        "FieldHeading" => bail!("`{object}` is a field heading; field headings cannot be duplicated"),
        kind => bail!("`{object}` is a {kind} object; only text objects can be duplicated"),
    }
    let name = pick_name(&listing, name, "Text")?;
    let bounds = Bounds { left, top, width: source.width, height: source.height };
    check_placement(part, &name, section_height(&listing, &source.section)?, bounds)?;
    let stream = contents(part)?;
    let run = object_run(&stream.record_tree(), stream.logical_bytes(), object)?;
    let replacement = insert_object(
        part,
        &NewObject { section: &source.section, template: run.bytes.clone(), name: &name, bounds, text: None, data_source: None },
    )?;
    let expected = ObjectSummary { name: name.clone(), left, top, ..ObjectSummary::of(source) };
    Ok(structure_edit(part, replacement, run.record_count(), 0, ListingChange::ObjectAdded(expected)))
}

/// Adds a one-line text object, formatted like the part's first plain text object (step 2, D5).
pub fn add_text(file: &RptFile, report: &str, section: &str, bounds: Bounds, text: &str, name: Option<&str>) -> Result<PlannedEdit> {
    if text.contains(['\n', '\r']) {
        bail!("the text contains a line break; a new text object holds a single line");
    }
    if text.contains('\0') {
        bail!("the text contains U+0000 (NUL), which a report string cannot store");
    }
    let part = file.part(report)?;
    let listing = PartListing::of(part);
    let name = pick_name(&listing, name, "Text")?;
    check_placement(part, &name, section_height(&listing, section)?, bounds)?;
    let stream = contents(part)?;
    let template = text_template(&stream.record_tree(), stream.logical_bytes())?;
    let replacement =
        insert_object(part, &NewObject { section, template: template.bytes.clone(), name: &name, bounds, text: Some(text), data_source: None })?;
    let expected = ObjectSummary {
        section: section.to_string(),
        name,
        kind: "Text",
        left: bounds.left,
        top: bounds.top,
        width: bounds.width,
        height: bounds.height,
        texts: vec![text.to_string()],
        source: None,
        end_section: None,
        end_bottom: None,
    };
    Ok(structure_edit(part, replacement, template.record_count(), 0, ListingChange::ObjectAdded(expected)))
}

/// The first text object in storage order that is not a field heading and holds one paragraph with
/// one literal run and no embedded field.
fn text_template(roots: &[RecordNode], logical: &[u8]) -> Result<Run> {
    (0..roots.len())
        .filter(|&first| roots[first].rtype == TEXT_OBJECT)
        .filter_map(|first| closing(roots, first).ok().map(|last| Run::new(roots, first, last)))
        .find(|run| is_plain_text(roots, logical, run))
        .ok_or_else(|| {
            anyhow!("this report has no text object to copy formatting from: one that is not a field heading, with one paragraph holding one plain run")
        })
}

fn is_plain_text(roots: &[RecordNode], logical: &[u8], run: &Run) -> bool {
    let opener = &roots[run.first];
    let mut text_runs = 0;
    let mut has_field = false;
    for root in &roots[run.first..=run.last] {
        root.walk(&mut |node| match node.rtype {
            inspect::TEXT_RUN => text_runs += 1,
            EMBEDDED_FIELD | FIELD_HEADING_LINK => has_field = true,
            _ => {}
        });
    }
    let one_paragraph = inspect::int_field(opener, logical, "paragraph_count") == Some(1);
    let not_heading = inspect::int_field(opener, logical, "is_field_heading") == Some(0);
    one_paragraph && not_heading && text_runs == 1 && !has_field
}

/// Adds a field object bound to a database field the part already defines and references (step 3, D5).
pub fn add_field(file: &RptFile, report: &str, section: &str, field: &str, bounds: Bounds, name: Option<&str>) -> Result<PlannedEdit> {
    let part = file.part(report)?;
    let listing = PartListing::of(part);
    let stream = contents(part)?;
    let (roots, logical) = (stream.record_tree(), stream.logical_bytes());
    let placeable = referenced_database_fields(part, &roots, logical)?;
    let index = placeable.iter().find(|(name, _)| name == field).map(|(_, index)| *index).ok_or_else(|| {
        let choices: Vec<&str> = placeable.iter().map(|(name, _)| name.as_str()).collect();
        anyhow!("`{field}` is not a database field this report already uses; choose one of: {}", choices.join(", "))
    })?;
    let base = field.rsplit('.').next().unwrap_or(field);
    let name = pick_name(&listing, name, base)?;
    check_placement(part, &name, section_height(&listing, section)?, bounds)?;
    let template = field_template(&roots, logical)?;
    let replacement = insert_object(
        part,
        &NewObject { section, template: template.bytes.clone(), name: &name, bounds, text: None, data_source: Some((field, index)) },
    )?;
    let expected = ObjectSummary {
        section: section.to_string(),
        name,
        kind: "Field",
        left: bounds.left,
        top: bounds.top,
        width: bounds.width,
        height: bounds.height,
        texts: Vec::new(),
        source: Some(format!("{{{field}}}")),
        end_section: None,
        end_bottom: None,
    };
    Ok(structure_edit(part, replacement, template.record_count(), 0, ListingChange::ObjectAdded(expected)))
}

/// Every non-blob database field the part references anywhere, as `table.field` and pool index,
/// sorted by name.
///
/// Field definitions do not store their table, so the name comes from the references. Each one is
/// checked against the definition at its index, and conflicting references are refused, so a new
/// object is never bound by a wrong index.
fn referenced_database_fields(part: &ReportPart, roots: &[RecordNode], logical: &[u8]) -> Result<Vec<(String, u16)>> {
    let definitions: Vec<&FieldDef> = part
        .rpt
        .report()
        .data_definition
        .field_definitions
        .iter()
        .filter(|definition| matches!(definition.kind, FieldKindData::Database(_)))
        .collect();
    let mut found: Vec<(String, u16)> = Vec::new();
    for (name, index) in database_references(roots, logical) {
        let column = name.rsplit('.').next().unwrap_or(&name);
        let Some(definition) = definitions.get(usize::from(index)).filter(|definition| definition.name == column) else {
            bail!("field `{name}` is stored with index {index}, which does not match this report's field definitions");
        };
        // A picture column is placed as a blob object, which this command does not build.
        if definition.value_type == FieldValueType::Blob {
            continue;
        }
        match found.iter().find(|(known, known_index)| *known == name || *known_index == index) {
            Some((known, known_index)) if *known != name || *known_index != index => {
                bail!("fields `{known}` and `{name}` are stored with conflicting indexes")
            }
            Some(_) => {}
            None => found.push((name, index)),
        }
    }
    found.sort();
    Ok(found)
}

/// Every set database field reference `(table.field, index)` the field tables decode in the part.
fn database_references(roots: &[RecordNode], logical: &[u8]) -> Vec<(String, u16)> {
    let mut references = Vec::new();
    for root in roots {
        root.walk(&mut |node| {
            let Some(record) = fields::read(node, logical, Dialect::Contents) else {
                return;
            };
            for read in record.fields {
                if let FieldValue::FieldRef { name, kind: DATABASE_POOL, index: Some(index) } = read.value
                    && name.contains('.')
                {
                    references.push((name, index));
                }
            }
        });
    }
    references
}

fn is_database_field_object(root: &RecordNode, logical: &[u8]) -> bool {
    root.rtype == FIELD_OBJECT
        && matches!(
            fields::field(root, logical, Dialect::Contents, "data_source").map(|read| read.value),
            Ok(FieldValue::FieldRef { kind: DATABASE_POOL, index: Some(_), .. })
        )
}

/// The first field object, in storage order, bound to a database field.
fn field_template(roots: &[RecordNode], logical: &[u8]) -> Result<Run> {
    let first = (0..roots.len())
        .find(|&index| is_database_field_object(&roots[index], logical))
        .ok_or_else(|| anyhow!("this report has no database field object to copy formatting from"))?;
    Ok(Run::new(roots, first, closing(roots, first)?))
}

/// Removes a text, field heading, field, line or box object and its formatting (step 4).
pub fn delete(file: &RptFile, report: &str, object: &str) -> Result<PlannedEdit> {
    let part = file.part(report)?;
    let listing = PartListing::of(part);
    let target = listing.object(object)?;
    match target.kind {
        "Text" | "FieldHeading" | "Field" | "Line" | "Box" => {}
        kind => bail!("`{object}` is a {kind} object; only text, field heading, field, line and box objects can be deleted"),
    }
    let stream = contents(part)?;
    let (roots, logical) = (stream.record_tree(), stream.logical_bytes());
    if let Some(heading) = heading_naming(&roots, logical, object) {
        bail!("`{object}` is named by the field heading `{heading}`; delete the heading first");
    }
    let run = object_run(&roots, logical, object)?;
    let mut new_logical = logical.to_vec();
    new_logical.drain(run.bytes.clone());
    let removed = reencode(part, new_logical)?;
    let replacement = {
        let stream = contents(&removed)?;
        let roots = stream.record_tree();
        let records = addressed(&roots);
        let (section_address, section_node) = find_section(&records, stream.logical_bytes(), &target.section)?;
        let object_count = count_field(section_node, stream.logical_bytes(), "object_count")?;
        patch_all(&removed, &[(section_address, vec![("object_count", FieldEdit::Int(object_count - 1))])])?
    };
    Ok(structure_edit(part, replacement, 0, run.record_count(), ListingChange::ObjectRemoved(object.to_string())))
}

/// The name of the field heading whose link names `field_object`, if any.
fn heading_naming(roots: &[RecordNode], logical: &[u8], field_object: &str) -> Option<String> {
    let link = (0..roots.len()).find(|&index| {
        roots[index].rtype == FIELD_HEADING_LINK
            && inspect::text_field(&roots[index], logical, "field_object_name").as_deref() == Some(field_object)
    })?;
    let heading = roots[..link].iter().rev().find(|root| root.rtype == TEXT_OBJECT)?;
    object_name(heading, logical)
}

/// Adds an empty section directly after `after`, in the same area, with its format flags (step 5).
pub fn add_section(file: &RptFile, report: &str, after: &str, height: i32, name: Option<&str>) -> Result<PlannedEdit> {
    if height < MIN_SIZE_TWIPS {
        bail!("a section must be at least {MIN_SIZE_TWIPS} twips high");
    }
    let part = file.part(report)?;
    let listing = PartListing::of(part);
    section_height(&listing, after)?;
    let after_layout_index = listing.sections.iter().position(|section| section.name == after).expect("checked above");
    let name = pick_name(&listing, name, "Section")?;
    let stream = contents(part)?;
    let (roots, logical) = (stream.record_tree(), stream.logical_bytes());
    let section = section_run(&roots, logical, after)?;
    let codes = area_section_codes(&roots, logical, section.area)?;
    let band = section.run.first;
    if roots.get(band + 2).map(|root| root.rtype) != Some(SECTION_FORMAT) {
        bail!("section `{after}` does not start with its band, codes and format records");
    }
    let close = &roots[section.run.last];
    let mut template = logical[roots[band].offset..roots[band + 2].content_end].to_vec();
    template.extend_from_slice(&logical[close.offset..close.content_end]);
    let at = close.content_end;
    let area_offset = roots[section.area].offset;
    let after_position = codes.iter().position(|&code_root| code_root == band + 1).expect("the section is in its area");

    let mut current = insert_bytes(part, at, &template)?;
    let renumbered: Vec<(RecordAddress, u16)> = {
        let stream = contents(&current)?;
        let roots = stream.record_tree();
        let new_codes = section_codes(&roots, root_index_at(&roots, area_offset)?)?;
        let records = addressed(&roots);
        new_codes
            .iter()
            .enumerate()
            .skip(after_position + 1)
            .map(|(position, &code_root)| Ok((address_at(&records, &roots[code_root])?, u16::try_from(position)?)))
            .collect::<Result<_>>()?
    };
    for (address, code) in renumbered {
        current = set_section_code(&current, address, code)?;
    }
    let patches = {
        let stream = contents(&current)?;
        let logical = stream.logical_bytes();
        let roots = stream.record_tree();
        let records = addressed(&roots);
        let inserted = at..at + template.len();
        let area = address_at(&records, &roots[root_index_at(&roots, area_offset)?])?;
        let section_count = count_field(record_at(&records, area)?, logical, "section_count")?;
        let mut patches = vec![
            (
                first_within(&records, &inserted, SECTION)?,
                vec![
                    ("name", FieldEdit::Text(name.clone())),
                    ("height", FieldEdit::Int(height.into())),
                    ("object_count", FieldEdit::Int(0)),
                ],
            ),
            (area, vec![("section_count", FieldEdit::Int(section_count + 1))]),
        ];
        let new_layout_index = i64::try_from(after_layout_index + 1)?;
        for (address, node) in records.iter().filter(|(address, _)| address.rtype == DRAWING_OBJECT) {
            let end = count_field(node, logical, "end_section_index")?;
            if end >= new_layout_index {
                patches.push((*address, vec![("end_section_index", FieldEdit::Int(end + 1))]));
            }
        }
        patches
    };
    let replacement = patch_all(&current, &patches)?;
    let kind = listing.sections[after_layout_index].kind.clone();
    let added = SectionSummary { kind, name, height };
    Ok(structure_edit(part, replacement, 4, 0, ListingChange::SectionAdded { after: after.to_string(), section: added }))
}

/// The root indexes of the section code records in an area, in order.
pub(crate) fn section_codes(roots: &[RecordNode], area: usize) -> Result<Vec<usize>> {
    let close = (area + 1..roots.len()).find(|&index| roots[index].rtype == AREA_CLOSE).context("an area without its close")?;
    Ok((area + 1..close).filter(|&index| is_band(roots[index].rtype)).map(|band| band + 1).collect())
}

/// As [`section_codes`], checked to hold 0, 1, 2, … in order.
pub(crate) fn area_section_codes(roots: &[RecordNode], logical: &[u8], area: usize) -> Result<Vec<usize>> {
    let codes = section_codes(roots, area)?;
    for (position, &code_root) in codes.iter().enumerate() {
        let node = &roots[code_root];
        let stored: Vec<u8> = node.runs(logical).flatten().collect();
        if node.rtype != SECTION_CODE || stored != u16::try_from(position)?.to_be_bytes() {
            bail!("the sections of this area are not numbered as expected, so its sections cannot be changed safely");
        }
    }
    Ok(codes)
}

pub(crate) fn root_index_at(roots: &[RecordNode], offset: usize) -> Result<usize> {
    roots.iter().position(|root| root.offset == offset).context("the area moved during the splice")
}

pub(crate) fn address_at(records: &[(RecordAddress, &RecordNode)], node: &RecordNode) -> Result<RecordAddress> {
    records
        .iter()
        .find(|(address, candidate)| address.rtype == node.rtype && candidate.offset == node.offset)
        .map(|(address, _)| *address)
        .context("a record has no address")
}

/// Writes a section's index within its area.
///
/// shortcut: rpt-rs has no field table for `0x009d`, so its two bytes are written directly and read
/// back; switch to a field edit if rpt-rs adds a table.
pub(crate) fn set_section_code(part: &ReportPart, address: RecordAddress, code: u16) -> Result<ReportPart> {
    let file_bytes =
        part.rpt.patch_record_bytes_with(RecordTag(SECTION_CODE), address.nth, 0, &code.to_be_bytes(), EditPolicy::Forced)?;
    let updated = ReportPart {
        label: part.label.clone(),
        stream_path: part.stream_path.clone(),
        subdocument_index: part.subdocument_index,
        rpt: Rpt::read(file_bytes.as_slice()).map_err(describe_open_error)?,
    };
    let stream = contents(&updated)?;
    let roots = stream.record_tree();
    let stored: Vec<u8> = record_at(&addressed(&roots), address)?.runs(stream.logical_bytes()).flatten().collect();
    if stored != code.to_be_bytes() {
        bail!("a section code does not read back as {code}");
    }
    Ok(updated)
}

fn structure_edit(part: &ReportPart, replacement: StreamReplacement, added: usize, removed: usize, listing: ListingChange) -> PlannedEdit {
    PlannedEdit {
        replacements: vec![replacement],
        expectation: Expectation::Structure(StructureCheck {
            stream_path: part.stream_path.clone(),
            added_records: added,
            removed_records: removed,
            listing,
        }),
    }
}

/// What the re-read output must show for an add or delete to count as correct (D6).
#[derive(Debug, Clone)]
pub struct StructureCheck {
    pub stream_path: String,
    pub added_records: usize,
    pub removed_records: usize,
    pub listing: ListingChange,
}

#[derive(Debug, Clone)]
pub enum ListingChange {
    ObjectAdded(ObjectSummary),
    ObjectRemoved(String),
    SectionAdded { after: String, section: SectionSummary },
    SectionResized { section: String, height: i32 },
    SectionMoved { section: String, place: Place },
    SectionShifted { section: String, dy: i32 },
    LineAdded { object: String, after: usize, text: String },
    LineDeleted { object: String, line: usize },
    /// `raw` is the 16.16 multiple of the line height.
    LineSpacingSet { object: String, raw: u32 },
}

/// What the listing check compares for each object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectSummary {
    pub section: String,
    pub name: String,
    pub kind: &'static str,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub texts: Vec<String>,
    pub source: Option<String>,
    pub end_section: Option<String>,
    pub end_bottom: Option<i32>,
}

impl ObjectSummary {
    fn of(object: &ObjectInfo) -> ObjectSummary {
        ObjectSummary {
            section: object.section.clone(),
            name: object.name.clone(),
            kind: object.kind,
            left: object.left,
            top: object.top,
            width: object.width,
            height: object.height,
            texts: object.text_runs.iter().map(|run| run.text.clone()).collect(),
            source: object.source.clone(),
            end_section: object.end_section.clone(),
            end_bottom: object.end_bottom,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionSummary {
    pub kind: String,
    pub name: String,
    pub height: i32,
}

impl StructureCheck {
    /// A line for people: what was added or removed.
    pub fn describe(&self) -> String {
        match &self.listing {
            ListingChange::ObjectAdded(object) => format!("added {} to {}", object.name, object.section),
            ListingChange::ObjectRemoved(name) => format!("deleted {name}"),
            ListingChange::SectionAdded { after, section } => format!("added section {} after {after}", section.name),
            ListingChange::SectionResized { section, height } => format!("resized {section} to {height} twips"),
            ListingChange::SectionMoved { section, place } => format!("moved {section} {place}"),
            ListingChange::SectionShifted { section, dy } => format!("shifted {section} by {dy} twips"),
            ListingChange::LineAdded { object, after, .. } => format!("added a line to {object} after line {}", after + 1),
            ListingChange::LineDeleted { object, line } => format!("deleted line {} of {object}", line + 1),
            ListingChange::LineSpacingSet { object, raw } => {
                format!("set the line spacing of {object} to {}", inspect::spacing_multiple(*raw))
            }
        }
    }

    /// The listing half of D6: exactly the expected object or section changed, nothing else.
    pub fn check_listing(&self, before: &RptFile, after: &RptFile) -> Result<()> {
        let find = |file: &RptFile| {
            file.parts
                .iter()
                .find(|part| part.stream_path == self.stream_path)
                .map(PartListing::of)
                .ok_or_else(|| anyhow!("stream {} is missing", self.stream_path))
        };
        let (old, new) = (find(before)?, find(after)?);
        let mut old_objects = object_summaries(&old);
        let mut new_objects = object_summaries(&new);
        let mut old_sections = section_summaries(&old);
        let mut new_sections = section_summaries(&new);
        match &self.listing {
            ListingChange::ObjectAdded(expected) => {
                let added = take_object(&mut new_objects, &expected.name)?;
                if added != *expected {
                    bail!("the new object `{}` does not read back as requested", expected.name);
                }
            }
            ListingChange::ObjectRemoved(name) => {
                take_object(&mut old_objects, name)?;
                if new_objects.iter().any(|object| object.name == *name) {
                    bail!("`{name}` is still listed after the delete");
                }
            }
            ListingChange::SectionAdded { after, section } => {
                let position = new_sections.iter().position(|listed| listed.name == section.name);
                let after_position = old_sections.iter().position(|listed| listed.name == *after);
                match (position, after_position) {
                    (Some(position), Some(after_position)) if position == after_position + 1 => {}
                    _ => bail!("section `{}` is not listed directly after `{after}`", section.name),
                }
                if new_sections.remove(position.unwrap_or_default()) != *section {
                    bail!("the new section `{}` does not read back as requested", section.name);
                }
            }
            ListingChange::SectionResized { section, height } => {
                old_sections.iter_mut().filter(|listed| listed.name == *section).for_each(|listed| listed.height = *height);
            }
            ListingChange::SectionMoved { section, place } => {
                let mut names: Vec<String> = old_sections.iter().map(|listed| listed.name.clone()).collect();
                place.apply(&mut names, section)?;
                old_sections.sort_by_key(|listed| names.iter().position(|name| *name == listed.name));
            }
            ListingChange::SectionShifted { section, dy } => {
                for object in old_objects.iter_mut().filter(|object| object.section == *section) {
                    object.top += dy;
                    object.end_bottom = object.end_bottom.map(|bottom| bottom + dy);
                }
            }
            ListingChange::LineAdded { object, .. } | ListingChange::LineDeleted { object, .. } | ListingChange::LineSpacingSet { object, .. } => {
                let expected = self.expected_lines(&old.object(object)?.lines)?;
                if new.object(object)?.lines != expected {
                    bail!("the lines of `{object}` do not read back as requested");
                }
                let texts: Vec<String> = expected.into_iter().flat_map(|line| line.texts).collect();
                old_objects.iter_mut().filter(|listed| listed.name == *object).for_each(|listed| listed.texts = texts.clone());
            }
        }
        if old_sections != new_sections {
            bail!("sections other than the requested one changed");
        }
        if old_objects != new_objects {
            bail!("objects other than the requested one changed");
        }
        Ok(())
    }
}

impl StructureCheck {
    fn expected_lines(&self, old: &[LineInfo]) -> Result<Vec<LineInfo>> {
        let mut lines = old.to_vec();
        match &self.listing {
            ListingChange::LineAdded { after, text, .. } => {
                let spacing = old.get(*after).ok_or_else(|| anyhow!("line {} is missing", after + 1))?.spacing;
                lines.insert(after + 1, LineInfo { texts: vec![text.clone()], fields: 0, spacing });
            }
            ListingChange::LineDeleted { line, .. } if *line < lines.len() => {
                lines.remove(*line);
            }
            ListingChange::LineSpacingSet { raw, .. } => lines.iter_mut().for_each(|line| line.spacing = Some(*raw)),
            _ => bail!("not a line change"),
        }
        Ok(lines)
    }
}

fn take_object(objects: &mut Vec<ObjectSummary>, name: &str) -> Result<ObjectSummary> {
    let position = objects.iter().position(|object| object.name == name).ok_or_else(|| anyhow!("`{name}` is not listed"))?;
    Ok(objects.remove(position))
}

/// Sorted by name, so a section move, which reorders the listing, compares equal.
fn object_summaries(listing: &PartListing) -> Vec<ObjectSummary> {
    let mut summaries: Vec<ObjectSummary> = listing.objects.iter().map(ObjectSummary::of).collect();
    summaries.sort_by(|a, b| a.name.cmp(&b.name));
    summaries
}

fn section_summaries(listing: &PartListing) -> Vec<SectionSummary> {
    listing
        .sections
        .iter()
        .map(|section| SectionSummary { kind: section.kind.clone(), name: section.name.clone(), height: section.height })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn fixture(name: &str) -> RptFile {
        RptFile::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/public").join(name)).unwrap()
    }

    fn rtypes(roots: &[RecordNode], run: &Run) -> Vec<u16> {
        roots[run.first..=run.last].iter().map(|root| root.rtype).collect()
    }

    #[test]
    fn finds_object_runs_by_name() {
        let file = fixture("02_product_catalog.rpt");
        let stream = contents(&file.parts[0]).unwrap();
        let (roots, logical) = (stream.record_tree(), stream.logical_bytes());
        for (name, opener) in [("Text3", TEXT_OBJECT), ("sku1", FIELD_OBJECT), ("Line1", LINE), ("Box1", BOX)] {
            let types = rtypes(&roots, &object_run(&roots, logical, name).unwrap());
            assert_eq!((types[0], *types.last().unwrap()), (opener, opener + 1), "{name}");
            assert!(!types[1..types.len() - 1].contains(&(opener + 1)), "{name} closes early");
        }
        assert!(object_run(&roots, logical, "Picture3").is_err());
    }

    #[test]
    fn finds_section_runs_and_their_area() {
        let file = fixture("22_shared_variables.rpt");
        let part = &file.parts[1];
        let stream = contents(part).unwrap();
        let (roots, logical) = (stream.record_tree(), stream.logical_bytes());
        let first = section_run(&roots, logical, "ReportHeaderSection1").unwrap();
        let second = section_run(&roots, logical, "ReportHeaderSection2").unwrap();
        assert_eq!(first.area, second.area, "both report header sections are in one area");
        assert_eq!(second.run.first, first.run.last + 1);
        assert_eq!(rtypes(&roots, &first.run), vec![0x008d, 0x009d, 0x00ff, 0x008e]);
        assert!(section_run(&roots, logical, "NoSuchSection").is_err());
    }

    #[test]
    fn picks_the_lowest_free_name_and_refuses_used_or_empty_names() {
        let file = fixture("02_product_catalog.rpt");
        let listing = PartListing::of(&file.parts[0]);
        assert_eq!(pick_name(&listing, None, "Text").unwrap(), "Text11");
        assert_eq!(pick_name(&listing, None, "Section").unwrap(), "Section6");
        assert_eq!(pick_name(&listing, Some("Notes"), "Text").unwrap(), "Notes");
        assert!(pick_name(&listing, Some("Text3"), "Text").is_err());
        assert!(pick_name(&listing, Some("Section3"), "Text").is_err());
        assert!(pick_name(&listing, Some(" "), "Text").is_err());
    }
}
