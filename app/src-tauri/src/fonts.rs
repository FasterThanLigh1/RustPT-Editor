//! Finds the fonts a report uses that are not installed.

use std::collections::{BTreeMap, HashSet};

use rpt_model::{Report, ReportObjectKind};
use serde::Serialize;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingFont {
    pub font: String,
    pub uses: Vec<FontUse>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FontUse {
    pub part: String,
    pub object: String,
}

/// Every font face the main report and its subreports use, with where each is used.
pub fn used_fonts(report: &Report) -> BTreeMap<String, Vec<FontUse>> {
    let mut used = BTreeMap::new();
    collect_part(report, "Main report", &mut used);
    for subreport in &report.subreports {
        collect_part(&subreport.report, &subreport.name, &mut used);
    }
    used
}

fn collect_part(report: &Report, part: &str, used: &mut BTreeMap<String, Vec<FontUse>>) {
    for area in &report.report_definition.areas {
        for section in &area.sections {
            for object in &section.objects {
                for face in object_faces(&object.kind) {
                    if face.trim().is_empty() {
                        continue;
                    }
                    let uses: &mut Vec<FontUse> = used.entry(face).or_default();
                    let font_use = FontUse { part: part.to_string(), object: object.name.clone() };
                    if !uses.contains(&font_use) {
                        uses.push(font_use);
                    }
                }
            }
        }
    }
}

fn object_faces(kind: &ReportObjectKind) -> Vec<String> {
    match kind {
        ReportObjectKind::Text(text) => {
            let mut faces = vec![text.font_color.font.name.clone()];
            for paragraph in &text.paragraphs {
                faces.extend(paragraph.runs.iter().filter_map(|run| run.font.as_ref().map(|f| f.name.clone())));
            }
            faces
        }
        ReportObjectKind::FieldHeading(heading) => vec![heading.font_color.font.name.clone()],
        ReportObjectKind::Field(field) => vec![field.font_color.font.name.clone()],
        _ => Vec::new(),
    }
}

/// The used fonts that match no installed family, ignoring case.
pub fn missing_fonts(used: BTreeMap<String, Vec<FontUse>>, installed_families: &[String]) -> Vec<MissingFont> {
    let installed: HashSet<String> = installed_families.iter().map(|family| family.to_lowercase()).collect();
    used.into_iter()
        .filter(|(font, _)| !installed.contains(&font.to_lowercase()))
        .map(|(font, uses)| MissingFont { font, uses })
        .collect()
}

pub fn installed_families() -> Vec<String> {
    rpt_text::FontDb::with_system_fonts().inventory().faces.into_iter().map(|face| face.family).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uses(font: &str) -> BTreeMap<String, Vec<FontUse>> {
        let mut used = BTreeMap::new();
        used.insert(
            font.to_string(),
            vec![
                FontUse { part: "Main report".into(), object: "Text1".into() },
                FontUse { part: "Main report".into(), object: "Text2".into() },
            ],
        );
        used
    }

    #[test]
    fn missing_font_is_named_with_its_objects() {
        let missing = missing_fonts(uses("Fake Font XYZ"), &["Arial".into()]);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].font, "Fake Font XYZ");
        assert_eq!(missing[0].uses.len(), 2);
    }

    #[test]
    fn installed_font_is_not_missing() {
        assert!(missing_fonts(uses("Arial"), &["Arial".into()]).is_empty());
    }

    #[test]
    fn match_ignores_case() {
        assert!(missing_fonts(uses("arial"), &["Arial".into()]).is_empty());
    }

    #[test]
    fn fixture_fonts_are_collected() {
        let used = used_fonts(&crate::test_support::fixture_report("02_product_catalog.rpt"));
        assert!(used.contains_key("Arial"));
        assert!(used["Arial"].iter().any(|u| u.object == "Text3"));
    }
}
