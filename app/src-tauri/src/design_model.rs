//! The design view's data: sections, objects and the field explorer of one report part, in twips.

use base64::Engine;
use rpt_model::{
    Area, Border, Color, FieldKindData, FontColor, Report, ReportObject, ReportObjectKind,
};
use rpt_save_spike::inspect::{ObjectInfo, PartListing, spacing_multiple};
use rpt_save_spike::lines;
use rpt_save_spike::rpt_file::ReportPart;
use rpt_save_spike::sections;
use rpt_save_spike::session::EditSession;
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignModel {
    pub page_width: i32,
    pub editable: bool,
    pub read_only_reason: Option<String>,
    pub sections: Vec<DesignSection>,
    pub explorer: Explorer,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignSection {
    pub label: String,
    /// The name stored in the report, which section commands address.
    pub name: String,
    /// The section's area, counted in layout order; sections move only within their area.
    pub area: usize,
    pub height: i32,
    /// The smallest height that still holds the section's objects; 0 in a read-only part.
    pub lowest_height: i32,
    /// For page headers and footers, the largest height the printable page leaves.
    pub highest_height: Option<i32>,
    pub suppressed: bool,
    pub background: Option<String>,
    pub objects: Vec<DesignObject>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignObject {
    pub name: String,
    pub kind: String,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub label: String,
    pub font: Option<FontStyle>,
    pub align: String,
    pub border: BorderStyle,
    pub line: Option<LineGeometry>,
    pub image: Option<String>,
    pub unsupported: bool,
    pub movable: bool,
    pub runs: Vec<DesignRun>,
    /// Whether lines can be added, deleted and spaced.
    pub lines_editable: bool,
    /// The first line's spacing as a multiple of the line height; `None` for an exact spacing.
    pub line_spacing: Option<f64>,
}

/// One text run as the properties panel lists it. `index` is the run's number among the
/// editable literal runs, used when changing it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignRun {
    /// The line (paragraph) holding the run, counted from 0.
    pub line: usize,
    pub index: Option<usize>,
    pub text: String,
    pub editable: bool,
}

/// Whether and how a part can be edited, from the edit session.
pub enum Editing<'a> {
    Allowed { listing: &'a PartListing, part: &'a ReportPart },
    ReadOnly(String),
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontStyle {
    pub face: String,
    pub size_pt: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub color: String,
}

/// CSS border styles per side (`none`, `solid`, `double`, `dashed`, `dotted`).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BorderStyle {
    pub top: String,
    pub bottom: String,
    pub left: String,
    pub right: String,
    pub color: Option<String>,
    pub background: Option<String>,
}

/// A line or box outline, in section coordinates.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineGeometry {
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
    pub thickness: i32,
    pub style: String,
    pub color: String,
    pub is_box: bool,
    pub fill: Option<String>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Explorer {
    pub tables: Vec<ExplorerTable>,
    pub formulas: Vec<ExplorerFormula>,
    pub parameters: Vec<String>,
    pub running_totals: Vec<String>,
    pub groups: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorerTable {
    pub name: String,
    pub fields: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorerFormula {
    pub name: String,
    pub text: String,
    pub syntax: String,
}

pub fn build(report: &Report, editing: Editing) -> DesignModel {
    let (allowed, read_only_reason) = match editing {
        Editing::Allowed { listing, part } => (Some((listing, part)), None),
        Editing::ReadOnly(reason) => (None, Some(reason)),
    };
    DesignModel {
        page_width: report.print_options.content_width.0,
        editable: allowed.is_some(),
        read_only_reason,
        sections: section_list(report, allowed),
        explorer: explorer(report),
    }
}

fn section_list(report: &Report, allowed: Option<(&PartListing, &ReportPart)>) -> Vec<DesignSection> {
    let listing = allowed.map(|(listing, _)| listing);
    let mut sections = Vec::new();
    for (area_index, area) in report.report_definition.areas.iter().enumerate() {
        for (index, section) in area.sections.iter().enumerate() {
            let limits = allowed.and_then(|(listing, part)| sections::height_limits(part, listing, &section.name).ok());
            sections.push(DesignSection {
                label: section_label(report, area, index),
                name: section.name.clone(),
                area: area_index,
                height: section.height.0,
                lowest_height: limits.map_or(0, |limits| limits.lowest),
                highest_height: limits.and_then(|limits| limits.highest),
                suppressed: section.format.base.suppress || area.format.base.suppress,
                background: section.format.background_color.map(css_color),
                objects: section.objects.iter().map(|object| design_object(object, listing)).collect(),
            });
        }
    }
    sections
}

/// Crystal Reports' section name, e.g. "Report Header a" or "Group Header #1a: Orders.Region - A".
fn section_label(report: &Report, area: &Area, index: usize) -> String {
    let letter = if area.sections.len() > 1 { section_letter(index) } else { String::new() };
    let name = match format!("{:?}", area.kind).as_str() {
        "ReportHeader" => "Report Header",
        "PageHeader" => "Page Header",
        "Detail" => "Details",
        "ReportFooter" => "Report Footer",
        "PageFooter" => "Page Footer",
        "GroupHeader" => return group_label(report, area, "Header", &letter),
        "GroupFooter" => return group_label(report, area, "Footer", &letter),
        _ => "Section",
    };
    if letter.is_empty() { name.to_string() } else { format!("{name} {letter}") }
}

fn group_label(report: &Report, area: &Area, side: &str, letter: &str) -> String {
    let Some(level) = area.group_level else {
        return format!("Group {side} {letter}").trim_end().to_string();
    };
    let mut label = format!("Group {side} #{}{letter}", level + 1);
    if let Some(group) = report.data_definition.groups.get(level) {
        let direction = if format!("{:?}", group.sort.direction).starts_with("Descending") {
            "D"
        } else {
            "A"
        };
        label.push_str(&format!(": {} - {direction}", group.condition_field));
    }
    label
}

/// a, b, ... z, aa, ab, ... as Crystal Reports letters extra sections.
fn section_letter(index: usize) -> String {
    let letters = b"abcdefghijklmnopqrstuvwxyz";
    if index < 26 {
        (letters[index] as char).to_string()
    } else {
        format!("{}{}", section_letter(index / 26 - 1), letters[index % 26] as char)
    }
}

fn design_object(object: &ReportObject, listing: Option<&PartListing>) -> DesignObject {
    let bounds = &object.bounds;
    let found = listing.and_then(|listing| listing.objects.iter().find(|info| info.name == object.name));
    let mut design = DesignObject {
        name: object.name.clone(),
        kind: kind_name(&object.kind).to_string(),
        left: bounds.left.0,
        top: bounds.top.0,
        width: bounds.width.0,
        height: bounds.height.0,
        label: String::new(),
        font: None,
        align: format!("{:?}", object.format.horizontal_alignment),
        border: border_style(&object.border),
        line: None,
        image: None,
        unsupported: is_unsupported(&object.kind),
        movable: found.is_some_and(EditSession::object_is_movable),
        runs: design_runs(&object.kind, found),
        lines_editable: found.is_some_and(lines::lines_editable),
        line_spacing: found.and_then(|info| info.lines.first()?.spacing).map(spacing_multiple),
    };
    match &object.kind {
        ReportObjectKind::Text(text) => {
            design.label = text.flattened_text();
            design.font = Some(font_style(&text.font_color));
        }
        ReportObjectKind::FieldHeading(heading) => {
            design.label = heading.text.clone();
            design.font = Some(font_style(&heading.font_color));
        }
        ReportObjectKind::Field(field) => {
            design.label = field_label(&field.data_source);
            design.font = Some(font_style(&field.font_color));
        }
        ReportObjectKind::Line(line) => {
            design.line = Some(line_geometry(object, &line.shape, false));
        }
        ReportObjectKind::Box(shape) => {
            design.line = Some(line_geometry(object, &shape.shape, true));
        }
        ReportObjectKind::Picture(picture) => {
            design.image = image_data_url(&format!("{:?}", picture.picture_type), &picture.data);
            design.label = object.name.clone();
        }
        ReportObjectKind::Subreport(subreport) => design.label = subreport.subreport_name.clone(),
        ReportObjectKind::BlobField(blob) => design.label = blob.data_source.clone(),
        _ => design.label = format!("{} {}", kind_name(&object.kind), object.name),
    }
    design
}

fn design_runs(kind: &ReportObjectKind, found: Option<&ObjectInfo>) -> Vec<DesignRun> {
    let stored = |index: usize, text: &str| {
        found
            .and_then(|info| info.text_runs.get(index))
            .is_some_and(|run| run.text == text && !run.text.contains('\u{FFFD}'))
    };
    match kind {
        ReportObjectKind::Text(text) => {
            let mut literal_index = 0;
            let mut runs = Vec::new();
            for (line, paragraph) in text.paragraphs.iter().enumerate() {
                for run in &paragraph.runs {
                    if run.field_ref.is_some() {
                        runs.push(DesignRun { line, index: None, text: run.text.clone(), editable: false });
                    } else {
                        let editable = stored(literal_index, &run.text);
                        runs.push(DesignRun { line, index: Some(literal_index), text: run.text.clone(), editable });
                        literal_index += 1;
                    }
                }
            }
            runs
        }
        ReportObjectKind::FieldHeading(heading) => match found.filter(|info| !info.text_runs.is_empty()) {
            Some(info) => info
                .text_runs
                .iter()
                .enumerate()
                .map(|(index, run)| DesignRun { line: 0, index: Some(index), text: run.text.clone(), editable: !run.text.contains('\u{FFFD}') })
                .collect(),
            None => vec![DesignRun { line: 0, index: None, text: heading.text.clone(), editable: false }],
        },
        _ => Vec::new(),
    }
}

pub fn kind_name(kind: &ReportObjectKind) -> &'static str {
    match kind {
        ReportObjectKind::Field(_) => "Field",
        ReportObjectKind::Text(_) => "Text",
        ReportObjectKind::FieldHeading(_) => "Text",
        ReportObjectKind::Box(_) => "Box",
        ReportObjectKind::Line(_) => "Line",
        ReportObjectKind::Picture(_) => "Picture",
        ReportObjectKind::Subreport(_) => "Subreport",
        ReportObjectKind::BlobField(_) => "BlobField",
        ReportObjectKind::Chart(_) => "Chart",
        ReportObjectKind::CrossTab(_) => "CrossTab",
        ReportObjectKind::OlapGrid => "OlapGrid",
        ReportObjectKind::Map => "Map",
        ReportObjectKind::Flash => "Flash",
        ReportObjectKind::Deferred(_) => "Deferred",
        ReportObjectKind::Unknown => "Unknown",
    }
}

pub fn is_unsupported(kind: &ReportObjectKind) -> bool {
    matches!(
        kind,
        ReportObjectKind::OlapGrid
            | ReportObjectKind::Map
            | ReportObjectKind::Flash
            | ReportObjectKind::Deferred(_)
            | ReportObjectKind::Unknown
    )
}

/// Field references already arrive as `{table.field}`, `{@formula}` or `Sum ({...})`; special
/// fields arrive bare, e.g. `PrintDate`, and show as "Print Date".
fn field_label(data_source: &str) -> String {
    if data_source.contains('{') {
        return data_source.to_string();
    }
    match data_source {
        "PageNofM" => "Page N of M".to_string(),
        other => split_camel_case(other),
    }
}

fn split_camel_case(name: &str) -> String {
    let mut out = String::new();
    for (index, character) in name.chars().enumerate() {
        if index > 0 && character.is_uppercase() {
            out.push(' ');
        }
        out.push(character);
    }
    out
}

fn font_style(font_color: &FontColor) -> FontStyle {
    let font = &font_color.font;
    FontStyle {
        face: font.name.clone(),
        size_pt: font.size_pt,
        bold: font.bold,
        italic: font.italic,
        underline: font.underline,
        strikethrough: font.strikethrough,
        color: css_color(font_color.color),
    }
}

fn border_style(border: &Border) -> BorderStyle {
    BorderStyle {
        top: css_line_style(&format!("{:?}", border.top)),
        bottom: css_line_style(&format!("{:?}", border.bottom)),
        left: css_line_style(&format!("{:?}", border.left)),
        right: css_line_style(&format!("{:?}", border.right)),
        color: border.border_color.map(css_color),
        background: border.background_color.map(css_color),
    }
}

fn css_line_style(line_style: &str) -> String {
    match line_style {
        "SingleLine" => "solid",
        "DoubleLine" => "double",
        "DashLine" | "DashedLine" => "dashed",
        "DotLine" | "DottedLine" => "dotted",
        _ => "none",
    }
    .to_string()
}

/// Lines and boxes store their style in the top border side and their far corner in the shape.
fn line_geometry(object: &ReportObject, shape: &rpt_model::DrawingShape, is_box: bool) -> LineGeometry {
    let style = css_line_style(&format!("{:?}", object.border.top));
    LineGeometry {
        x1: object.bounds.left.0,
        y1: object.bounds.top.0,
        x2: shape.right.0,
        y2: shape.bottom.0,
        thickness: shape.line_thickness.0,
        style: if style == "none" && !is_box { "solid".into() } else { style },
        color: object.border.border_color.map(css_color).unwrap_or_else(|| "#000000".into()),
        is_box,
        fill: object.border.background_color.map(css_color),
    }
}

fn image_data_url(picture_type: &str, data: &[u8]) -> Option<String> {
    let mime = match picture_type {
        "Bitmap" => "image/bmp",
        "Jpeg" | "JPEG" => "image/jpeg",
        "Png" | "PNG" => "image/png",
        _ => return None,
    };
    if data.is_empty() {
        return None;
    }
    let encoded = base64::engine::general_purpose::STANDARD.encode(data);
    Some(format!("data:{mime};base64,{encoded}"))
}

pub fn css_color(color: Color) -> String {
    if color.a == 255 {
        format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
    } else {
        format!("rgba({},{},{},{:.3})", color.r, color.g, color.b, color.a as f32 / 255.0)
    }
}

fn explorer(report: &Report) -> Explorer {
    let mut explorer = Explorer {
        tables: report
            .database
            .tables
            .iter()
            .map(|table| ExplorerTable {
                name: table.alias.clone(),
                fields: table.data_fields.iter().map(|field| field.name.clone()).collect(),
            })
            .collect(),
        ..Explorer::default()
    };
    for definition in &report.data_definition.field_definitions {
        match &definition.kind {
            FieldKindData::Formula(formula) => explorer.formulas.push(ExplorerFormula {
                name: definition.name.clone(),
                text: formula.text.0.clone(),
                syntax: format!("{:?}", formula.syntax),
            }),
            FieldKindData::Parameter(_) => explorer.parameters.push(definition.name.clone()),
            FieldKindData::RunningTotal(_) => explorer.running_totals.push(definition.name.clone()),
            _ => {}
        }
    }
    for (index, group) in report.data_definition.groups.iter().enumerate() {
        explorer.groups.push(format!("Group #{}: {}", index + 1, group.condition_field));
    }
    explorer
}

/// Looks an object up by name across all sections.
#[cfg(test)]
pub fn find_object<'a>(model: &'a DesignModel, name: &str) -> Option<&'a DesignObject> {
    model.sections.iter().flat_map(|section| &section.objects).find(|object| object.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{fixture_report, FIXTURES};

    #[test]
    fn product_catalog_sections_and_labels() {
        let report = fixture_report("02_product_catalog.rpt");
        let model = build(&report, Editing::ReadOnly(String::new()));
        let labels: Vec<&str> = model.sections.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels[0], "Report Header");
        assert_eq!(labels[1], "Page Header");
        assert_eq!(labels[2], "Group Header #1: cat_division.name - A");
        assert!(labels.contains(&"Details"));
        assert_eq!(model.page_width, report.print_options.content_width.0);

        let title = find_object(&model, "Text3").unwrap();
        assert_eq!((title.left, title.top, title.width, title.height), (1200, 120, 4200, 240));
        assert_eq!(title.label, "MERIDIAN GLOBAL LOGISTICS");
        assert_eq!(title.font.as_ref().unwrap().face, "Arial");

        assert_eq!(find_object(&model, "ReportTitle1").unwrap().label, "Report Title");
        assert!(model.sections.iter().flat_map(|s| &s.objects).any(|o| o.label == "{@Price}"));
        assert_eq!(find_object(&model, "Text1").unwrap().label, "Product");
        assert!(find_object(&model, "Line1").unwrap().line.is_some());
    }

    #[test]
    fn every_fixture_builds_with_no_unsupported_surprises() {
        for name in FIXTURES {
            let report = fixture_report(name);
            let model = build(&report, Editing::ReadOnly(String::new()));
            assert!(!model.sections.is_empty(), "{name}");
            for subreport in &report.subreports {
                assert!(!build(&subreport.report, Editing::ReadOnly(String::new())).sections.is_empty(), "{name}/{}", subreport.name);
            }
        }
    }

    #[test]
    fn explorer_lists_formulas_with_text() {
        let model = build(&fixture_report("22_shared_variables.rpt"), Editing::ReadOnly(String::new()));
        let formula = model.explorer.formulas.iter().find(|f| f.name == "LblTitle").unwrap();
        assert!(!formula.text.is_empty());
        assert_eq!(formula.syntax, "Crystal");
        assert!(!model.explorer.tables.is_empty());
    }

    #[test]
    fn multi_section_group_gets_letter_after_number() {
        let mut report = fixture_report("02_product_catalog.rpt");
        let area = report.report_definition.areas.iter_mut().find(|a| a.group_level == Some(0)).unwrap();
        let copy = area.sections[0].clone();
        area.sections.push(copy);
        let labels: Vec<String> = build(&report, Editing::ReadOnly(String::new())).sections.into_iter().map(|s| s.label).collect();
        assert!(labels.contains(&"Group Header #1a: cat_division.name - A".to_string()));
        assert!(labels.contains(&"Group Header #1b: cat_division.name - A".to_string()));
    }

    #[test]
    fn editing_flags_follow_the_session() {
        let file = rpt_save_spike::rpt_file::RptFile::open(&crate::test_support::fixture_path("02_product_catalog.rpt")).unwrap();
        let listing = PartListing::of(&file.parts[0]);
        let report = fixture_report("02_product_catalog.rpt");
        let model = build(&report, Editing::Allowed { listing: &listing, part: &file.parts[0] });
        assert!(model.editable);
        let footer = model.sections.iter().find(|section| section.label == "Page Footer").unwrap();
        assert_eq!((footer.name.as_str(), footer.lowest_height), ("Section5", 360));
        assert!(footer.highest_height.is_some());
        assert_eq!(model.sections.iter().filter(|section| section.area == footer.area).count(), 1);
        let objects: Vec<&DesignObject> = model.sections.iter().flat_map(|s| &s.objects).collect();
        assert!(objects.iter().filter(|o| o.kind == "Line" || o.kind == "Box" || o.kind == "Picture").all(|o| !o.movable));
        assert!(objects.iter().any(|o| o.kind == "Field" && o.movable));
        let title = find_object(&model, "Text3").unwrap();
        assert!(title.movable && title.runs.iter().any(|run| run.editable && run.text == "MERIDIAN GLOBAL LOGISTICS"));

        let read_only = build(&report, Editing::ReadOnly("no".into()));
        assert!(!read_only.editable && read_only.sections.iter().flat_map(|s| &s.objects).all(|o| !o.movable));
    }

    #[test]
    fn section_letters() {
        assert_eq!(section_letter(0), "a");
        assert_eq!(section_letter(25), "z");
        assert_eq!(section_letter(26), "aa");
    }

    #[test]
    fn unsupported_kinds() {
        assert!(is_unsupported(&ReportObjectKind::Unknown));
        assert!(is_unsupported(&ReportObjectKind::OlapGrid));
        assert!(!is_unsupported(&ReportObjectKind::Text(Default::default())));
    }
}
