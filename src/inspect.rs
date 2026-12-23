//! The listing behind `rpt inspect`, and the mapping from object and formula names to records.

use std::fmt::Write as _;

use rpt_reader::fields::{self, FieldValue};
use rpt_reader::model::{DrawingShape, ReportObject, ReportObjectKind};
use rpt_reader::raw::{Dialect, RecordNode};
use rpt_reader::StreamId;

use crate::rpt_file::{ReportPart, RptFile};

pub const OBJECT_NAME: u16 = 0x009e;
pub const OBJECT_POSITION: u16 = 0x00be;
pub const TEXT_RUN: u16 = 0x00c2;
pub const FORMULA: u16 = 0x0076;
const NAMED_VALUE: u16 = 0x0071;
const FONT: u16 = 0x0008;
/// Single line spacing as a 16.16 multiple.
pub const SINGLE_SPACING: u32 = 0x0001_0000;

/// A 16.16 line spacing as a multiple of the line height, rounded to hundredths.
pub fn spacing_multiple(raw: u32) -> f64 {
    (f64::from(raw) / f64::from(SINGLE_SPACING) * 100.0).round() / 100.0
}

/// Where a record sits: its type and its 0-based pre-order index among records of that type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordAddress {
    pub rtype: u16,
    pub nth: usize,
}

#[derive(Debug, Clone)]
pub struct FontInfo {
    pub face: String,
    pub points: u32,
    pub weight: u32,
}

#[derive(Debug, Clone)]
pub struct TextRunInfo {
    pub text: String,
    pub record: RecordAddress,
}

/// One line (paragraph) of a text object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineInfo {
    /// The line's literal text runs, in order.
    pub texts: Vec<String>,
    /// How many embedded fields the line holds.
    pub fields: usize,
    /// The line spacing as a 16.16 multiple of the font's line height; `None` for an exact spacing.
    pub spacing: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct ObjectInfo {
    pub section_index: usize,
    pub section: String,
    pub name: String,
    pub kind: &'static str,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub font: Option<FontInfo>,
    pub text_runs: Vec<TextRunInfo>,
    /// A text object's lines; empty for other kinds.
    pub lines: Vec<LineInfo>,
    /// A field object's data source, such as `{product.sku}`.
    pub source: Option<String>,
    /// The section a line or box ends in.
    pub end_section: Option<String>,
    /// A line's or box's far-corner y, measured from the top of its end section.
    pub end_bottom: Option<i32>,
    /// `None` when the records found for this name do not agree with the decoded model.
    pub records: Option<ObjectRecords>,
}

#[derive(Debug, Clone, Copy)]
pub struct ObjectRecords {
    pub name_record: RecordAddress,
    pub position_record: RecordAddress,
}

#[derive(Debug, Clone)]
pub struct SectionInfo {
    pub kind: String,
    pub name: String,
    pub height: i32,
    /// The index of the area holding the section, counted in layout order.
    pub area: usize,
}

#[derive(Debug, Clone)]
pub struct FormulaInfo {
    pub name: String,
    pub text: String,
    /// 0 = Crystal syntax, 1 = Basic syntax, `None` when the record does not say.
    pub syntax: Option<u32>,
    pub record: RecordAddress,
}

pub struct PartListing {
    pub sections: Vec<SectionInfo>,
    pub objects: Vec<ObjectInfo>,
    pub formulas: Vec<FormulaInfo>,
}

impl PartListing {
    pub fn of(part: &ReportPart) -> PartListing {
        let segments = object_segments(part);
        let report = part.rpt.report();
        let section_names: Vec<&str> =
            report.report_definition.areas.iter().flat_map(|area| &area.sections).map(|section| section.name.as_str()).collect();
        let mut sections = Vec::new();
        let mut objects = Vec::new();
        for (area_index, area) in report.report_definition.areas.iter().enumerate() {
            for section in &area.sections {
                let section_index = sections.len();
                sections.push(SectionInfo {
                    kind: format!("{:?}", section.kind),
                    name: section.name.clone(),
                    height: section.height.0,
                    area: area_index,
                });
                for object in &section.objects {
                    let mut info = describe_object(section_index, &section.name, object, &segments);
                    info.end_section = end_section_index(object)
                        .and_then(|index| section_names.get(usize::from(index)))
                        .map(|name| name.to_string());
                    info.end_bottom = drawing_shape(object).map(|shape| shape.bottom.0);
                    objects.push(info);
                }
            }
        }
        PartListing { sections, objects, formulas: formulas(part) }
    }

    pub fn text_object_count(&self) -> usize {
        self.objects.iter().filter(|object| object.kind == "Text").count()
    }

    pub fn text_run_count(&self) -> usize {
        self.objects.iter().map(|object| object.text_runs.len()).sum()
    }

    pub fn object(&self, name: &str) -> anyhow::Result<&ObjectInfo> {
        self.objects.iter().find(|object| object.name == name).ok_or_else(|| {
            let choices: Vec<&str> = self.objects.iter().map(|object| object.name.as_str()).collect();
            anyhow::anyhow!("no object named `{name}`; choose one of: {}", choices.join(", "))
        })
    }

    pub fn formula(&self, name: &str) -> anyhow::Result<&FormulaInfo> {
        let wanted = name.trim().trim_start_matches('@');
        let matches: Vec<&FormulaInfo> =
            self.formulas.iter().filter(|formula| formula.name == wanted).collect();
        match matches.as_slice() {
            [single] => Ok(single),
            [] => {
                let choices: Vec<&str> =
                    self.formulas.iter().map(|formula| formula.name.as_str()).collect();
                anyhow::bail!("no formula named `{wanted}`; choose one of: {}", choices.join(", "))
            }
            _ => anyhow::bail!("formula name `{wanted}` is used {} times, so it is ambiguous", matches.len()),
        }
    }
}

/// The records found between one `0x009e ObjectName` and the next, in pre-order.
#[derive(Debug, Default)]
struct Segment {
    name: String,
    width: i32,
    height: i32,
    name_record: Option<RecordAddress>,
    position: Option<(i32, i32, RecordAddress)>,
    font: Option<FontInfo>,
    text_runs: Vec<TextRunInfo>,
}

fn object_segments(part: &ReportPart) -> Vec<Segment> {
    let Some(stream) = part.rpt.stream(&StreamId::Contents) else {
        return Vec::new();
    };
    let logical = stream.logical_bytes();
    let mut counter = TypeCounter::default();
    let mut segments: Vec<Segment> = Vec::new();
    for root in stream.record_tree() {
        root.walk(&mut |node| {
            let address = counter.next(node.rtype);
            match node.rtype {
                OBJECT_NAME => segments.push(Segment {
                    name: text_field(node, logical, "name").unwrap_or_default(),
                    width: int_field(node, logical, "width").unwrap_or_default(),
                    height: int_field(node, logical, "height").unwrap_or_default(),
                    name_record: Some(address),
                    ..Segment::default()
                }),
                OBJECT_POSITION => {
                    if let Some(segment) = segments.last_mut().filter(|s| s.position.is_none()) {
                        let left = int_field(node, logical, "left").unwrap_or_default();
                        let top = int_field(node, logical, "top").unwrap_or_default();
                        segment.position = Some((left, top, address));
                    }
                }
                FONT => {
                    if let Some(segment) = segments.last_mut().filter(|s| s.font.is_none()) {
                        segment.font = Some(FontInfo {
                            face: text_field(node, logical, "face_name").unwrap_or_default(),
                            points: int_field(node, logical, "size_points").unwrap_or_default() as u32,
                            weight: int_field(node, logical, "weight").unwrap_or_default() as u32,
                        });
                    }
                }
                TEXT_RUN => {
                    if let Some(segment) = segments.last_mut() {
                        let text = text_field(node, logical, "text").unwrap_or_default();
                        segment.text_runs.push(TextRunInfo { text, record: address });
                    }
                }
                _ => {}
            }
        });
    }
    segments
}

fn describe_object(section_index: usize, section: &str, object: &ReportObject, segments: &[Segment]) -> ObjectInfo {
    let segment = segments.iter().find(|segment| segment.name == object.name);
    let bounds = &object.bounds;
    // Edits address records, so an object is editable only when its records agree with the model.
    let records = segment.and_then(|segment| {
        let (left, top, position_record) = segment.position?;
        let layout_agrees = left == bounds.left.0
            && top == bounds.top.0
            && segment.width == bounds.width.0
            && segment.height == bounds.height.0;
        layout_agrees.then_some(ObjectRecords { name_record: segment.name_record?, position_record })
    });
    let text_runs = match segment {
        Some(segment) if runs_agree(object, &segment.text_runs) => segment.text_runs.clone(),
        _ => Vec::new(),
    };
    ObjectInfo {
        section_index,
        section: section.to_string(),
        name: object.name.clone(),
        kind: kind_name(&object.kind),
        left: bounds.left.0,
        top: bounds.top.0,
        width: bounds.width.0,
        height: bounds.height.0,
        font: segment.and_then(|segment| segment.font.clone()),
        text_runs,
        lines: lines_of(object),
        source: match &object.kind {
            ReportObjectKind::Field(field) => Some(field.data_source.clone()),
            _ => None,
        },
        end_section: None,
        end_bottom: None,
        records,
    }
}

fn lines_of(object: &ReportObject) -> Vec<LineInfo> {
    let ReportObjectKind::Text(text) = &object.kind else {
        return Vec::new();
    };
    text.paragraphs
        .iter()
        .map(|paragraph| LineInfo {
            texts: paragraph.runs.iter().filter(|run| run.field_ref.is_none()).map(|run| run.text.clone()).collect(),
            fields: paragraph.runs.iter().filter(|run| run.field_ref.is_some()).count(),
            spacing: paragraph.indent.line_spacing.multiple().map(|_| paragraph.indent.line_spacing.raw),
        })
        .collect()
}

fn drawing_shape(object: &ReportObject) -> Option<&DrawingShape> {
    match &object.kind {
        ReportObjectKind::Line(line) => Some(&line.shape),
        ReportObjectKind::Box(shape) => Some(&shape.shape),
        _ => None,
    }
}

fn end_section_index(object: &ReportObject) -> Option<u16> {
    drawing_shape(object).map(|shape| shape.end_section_index)
}

fn runs_agree(object: &ReportObject, segment_runs: &[TextRunInfo]) -> bool {
    let segment_texts: Vec<&str> = segment_runs.iter().map(|run| run.text.as_str()).collect();
    match &object.kind {
        ReportObjectKind::Text(text) => {
            let model_runs: Vec<&str> = text
                .paragraphs
                .iter()
                .flat_map(|paragraph| paragraph.runs.iter())
                .filter(|run| run.field_ref.is_none())
                .map(|run| run.text.as_str())
                .collect();
            segment_texts == model_runs
        }
        ReportObjectKind::FieldHeading(heading) => segment_texts.concat() == heading.text,
        _ => false,
    }
}

fn formulas(part: &ReportPart) -> Vec<FormulaInfo> {
    let Some(stream) = part.rpt.stream(&StreamId::Contents) else {
        return Vec::new();
    };
    let logical = stream.logical_bytes();
    let mut counter = TypeCounter::default();
    let mut found = Vec::new();
    for root in stream.record_tree() {
        root.walk(&mut |node| {
            let address = counter.next(node.rtype);
            if node.rtype != FORMULA {
                return;
            }
            let name = node
                .children
                .iter()
                .find(|child| child.rtype == NAMED_VALUE)
                .and_then(|child| text_field(child, logical, "name"))
                .unwrap_or_default();
            if name.is_empty() {
                return;
            }
            found.push(FormulaInfo {
                name,
                text: text_field(node, logical, "text").unwrap_or_default(),
                syntax: int_field(node, logical, "syntax").map(|value| value as u32),
                record: address,
            });
        });
    }
    found
}

/// Counts records per type in walk order, giving each its pre-order index.
#[derive(Default)]
pub(crate) struct TypeCounter(std::collections::HashMap<u16, usize>);

impl TypeCounter {
    pub(crate) fn next(&mut self, rtype: u16) -> RecordAddress {
        let seen = self.0.entry(rtype).or_insert(0);
        let address = RecordAddress { rtype, nth: *seen };
        *seen += 1;
        address
    }
}

fn read_field(node: &RecordNode, logical: &[u8], name: &str) -> Option<FieldValue> {
    let record = fields::read(node, logical, Dialect::Contents)?;
    record.fields.into_iter().find(|field| field.path == name).map(|field| field.value)
}

pub(crate) fn text_field(node: &RecordNode, logical: &[u8], name: &str) -> Option<String> {
    match read_field(node, logical, name)? {
        FieldValue::Text(text) => Some(text),
        _ => None,
    }
}

pub(crate) fn int_field(node: &RecordNode, logical: &[u8], name: &str) -> Option<i32> {
    match read_field(node, logical, name)? {
        FieldValue::Int(value) => Some(value),
        FieldValue::Uint(value) => i32::try_from(value).ok(),
        _ => None,
    }
}

fn kind_name(kind: &ReportObjectKind) -> &'static str {
    match kind {
        ReportObjectKind::Field(_) => "Field",
        ReportObjectKind::Text(_) => "Text",
        ReportObjectKind::FieldHeading(_) => "FieldHeading",
        ReportObjectKind::Box(_) => "Box",
        ReportObjectKind::Line(_) => "Line",
        ReportObjectKind::Picture(_) => "Picture",
        ReportObjectKind::Subreport(_) => "Subreport",
        ReportObjectKind::BlobField(_) => "BlobField",
        ReportObjectKind::Chart(_) => "Chart",
        ReportObjectKind::CrossTab(_) => "CrossTab",
        _ => "Other",
    }
}

/// The text `rpt inspect` prints. Report text appears only when `show_text` is set.
pub fn render(file: &RptFile, show_text: bool) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "streams: {} (zlibBLOB: {}, Embedding: {}, SavedRecordsStream: {})",
        file.stream_paths.len(),
        file.count_entries("zlibBLOB"),
        file.count_entries("Embedding"),
        file.count_entries("SavedRecordsStream"),
    );
    for part in &file.parts {
        render_part(&mut out, part, show_text);
    }
    out
}

fn render_part(out: &mut String, part: &ReportPart, show_text: bool) {
    let listing = PartListing::of(part);
    let _ = writeln!(out, "\nreport {} [{}]", part.display_name(), part.stream_path);
    let _ = writeln!(
        out,
        "  sections: {}  objects: {}  text objects: {}  text runs: {}  formulas: {}",
        listing.sections.len(),
        listing.objects.len(),
        listing.text_object_count(),
        listing.text_run_count(),
        listing.formulas.len(),
    );
    for (section_index, section) in listing.sections.iter().enumerate() {
        let _ = writeln!(out, "  section {} \"{}\" height={} area={}", section.kind, section.name, section.height, section.area);
        for object in listing.objects.iter().filter(|object| object.section_index == section_index) {
            render_object(out, object, show_text);
        }
    }
    for formula in &listing.formulas {
        let _ = writeln!(out, "  formula @{}", formula.name);
        if show_text {
            let _ = writeln!(out, "    {}", formula.text.replace('\n', "\n    "));
        }
    }
}

fn render_object(out: &mut String, object: &ObjectInfo, show_text: bool) {
    let font = object
        .font
        .as_ref()
        .map(|font| format!("{} {}pt weight={}", font.face, font.points, font.weight))
        .unwrap_or_else(|| "-".to_string());
    let editable = if object.records.is_some() { "" } else { "  (not editable)" };
    let source = object.source.as_ref().map(|source| format!(" source={source}")).unwrap_or_default();
    let end = match (&object.end_section, object.end_bottom) {
        (Some(section), Some(bottom)) => format!(" end={section}@{bottom}"),
        _ => String::new(),
    };
    let lines = if object.lines.len() > 1 { format!(" lines={}", object.lines.len()) } else { String::new() };
    let spacing = match object.lines.first().map(|line| line.spacing) {
        Some(Some(SINGLE_SPACING)) | None => String::new(),
        Some(Some(raw)) => format!(" spacing={}", spacing_multiple(raw)),
        Some(None) => " spacing=exact".to_string(),
    };
    let _ = writeln!(
        out,
        "    object {} kind={} left={} top={} width={} height={} font={}{}{}{}{}{}",
        object.name, object.kind, object.left, object.top, object.width, object.height, font, source, end, lines, spacing, editable
    );
    if show_text {
        for (index, run) in object.text_runs.iter().enumerate() {
            let _ = writeln!(out, "      run {index}: {}", run.text);
        }
    }
}
