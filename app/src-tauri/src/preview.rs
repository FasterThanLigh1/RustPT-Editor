//! Renders a report part into pages with rpt-render, and pages into PDF.

use std::path::Path;

use rpt_data::Parameters;
use rpt_model::{CurrencySymbolFormat, Paragraph, Report, ReportObject, ReportObjectKind, TextObject, TextRun};
use rpt_pages::PagedDocument;
use rpt_render::{FontSource, PdfBackend, PdfOptions, RenderOptions, RenderSource, render_backend, render_with};

use crate::xml_data::XmlData;

pub fn render(part: &Report, data: &XmlData, parameters: Parameters) -> Result<PagedDocument, String> {
    let prepared = with_layout_workarounds(part);
    let rows = data.rows(&prepared)?;
    Ok(render_with(
        &prepared,
        RenderOptions {
            datasource: RenderSource::Rows(rows.as_ref()),
            params: parameters,
            scope: Some(data),
            fonts: FontSource::System,
            ..RenderOptions::default()
        },
    ))
}

/// A copy of the report with the rpt-layout gaps below patched over.
fn with_layout_workarounds(report: &Report) -> Report {
    let mut copy = report.clone();
    apply_layout_workarounds(&mut copy);
    copy
}

fn apply_layout_workarounds(report: &mut Report) {
    for area in &mut report.report_definition.areas {
        for section in &mut area.sections {
            for object in &mut section.objects {
                heading_as_text(object);
                drop_empty_currency_symbol(object);
            }
        }
    }
    for subreport in &mut report.subreports {
        apply_layout_workarounds(&mut subreport.report);
        clear_top_left_margins(&mut subreport.report);
    }
}

/// shortcut: rpt-layout at 3f5beb5 skips field headings, so they become text objects here; drop
/// this when the pin moves to a commit that renders them.
fn heading_as_text(object: &mut ReportObject) {
    let ReportObjectKind::FieldHeading(heading) = &object.kind else { return };
    object.kind = ReportObjectKind::Text(TextObject {
        text: heading.text.clone(),
        max_lines: heading.max_lines,
        font_color: heading.font_color.clone(),
        reading_order: heading.reading_order,
        display: heading.text.clone(),
        paragraphs: vec![Paragraph {
            runs: vec![TextRun { text: heading.text.clone(), ..TextRun::default() }],
            ..Paragraph::default()
        }],
        ..TextObject::default()
    });
}

/// shortcut: rpt-layout at 3f5beb5 shows the locale's "$" when a field stores an empty currency
/// symbol, where Crystal Reports shows none; drop this when the pin moves to a commit that does.
fn drop_empty_currency_symbol(object: &mut ReportObject) {
    let ReportObjectKind::Field(field) = &mut object.kind else { return };
    let Some(format) = &mut field.format else { return };
    for slot in [&mut format.numeric, &mut format.currency_numeric] {
        if slot.currency_symbol_text.is_empty() {
            slot.currency_symbol = CurrencySymbolFormat::NoSymbol;
        }
    }
}

/// shortcut: rpt-layout at 3f5beb5 subtracts a subreport's left/top margins from draw-ops that are
/// already printable-relative, so content with margins shifts out of its box and is clipped; drop
/// this when the pin moves to a commit that fixes `format_subreport`.
fn clear_top_left_margins(subreport: &mut Report) {
    let margins = &mut subreport.print_options.margins;
    margins.left.0 = 0;
    margins.top.0 = 0;
}

pub fn pdf_bytes(document: &PagedDocument) -> Vec<u8> {
    let options = PdfOptions { fonts: FontSource::System, ..PdfOptions::default() };
    render_backend(document, &PdfBackend, &options)
}

/// Writes the PDF through a temporary file, so a failed export leaves nothing behind.
pub fn export_pdf(document: &PagedDocument, path: &Path) -> Result<(), String> {
    rpt_save_spike::save::write_atomically(path, &pdf_bytes(document))
        .map_err(|error| format!("Cannot write {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dataset_xml::parse;
    use crate::test_support::{fixture_report, synthetic_path};

    fn rendered(name: &str) -> PagedDocument {
        let report = fixture_report(&format!("{name}.rpt"));
        let xml = std::fs::read_to_string(synthetic_path(&format!("{name}.xml"))).unwrap();
        let data = XmlData::load(&parse(&xml).unwrap(), &report, true).unwrap();
        render(&report, &data, Parameters::new()).unwrap()
    }

    fn page_texts(document: &PagedDocument) -> Vec<String> {
        document
            .pages
            .iter()
            .flat_map(|page| &page.ops)
            .filter_map(|op| match op {
                rpt_pages::DrawOp::Text(run) => Some(run.text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn headings_and_xml_rows_appear_on_the_page() {
        let document = rendered("02_product_catalog");
        let texts = page_texts(&document);
        assert!(texts.iter().any(|text| text == "Product"), "heading missing");
        assert!(texts.iter().any(|text| text.contains("Mẫu 1")), "xml row missing");
    }

    fn op_positions(document: &PagedDocument) -> Vec<(i32, i32)> {
        let ops = document.pages.iter().flat_map(|page| &page.ops);
        ops.map(|op| (op.bounds().left.0, op.bounds().top.0)).collect()
    }

    #[test]
    fn empty_currency_symbol_shows_no_symbol() {
        let mut report = fixture_report("02_product_catalog.rpt");
        let xml = std::fs::read_to_string(synthetic_path("02_product_catalog.xml")).unwrap();
        let data = XmlData::load(&parse(&xml).unwrap(), &report, true).unwrap();
        let sections = report.report_definition.areas.iter_mut().flat_map(|area| &mut area.sections);
        let count = sections
            .flat_map(|section| &mut section.objects)
            .find(|object| object.name == "Countofproductid4")
            .expect("count field");
        let ReportObjectKind::Field(count) = &mut count.kind else { panic!("not a field") };
        let mut format = count.format.clone().unwrap_or_default();
        format.common.use_system_defaults = false;
        format.numeric.currency_symbol = CurrencySymbolFormat::FixedSymbol;
        format.numeric.currency_symbol_text = String::new();
        format.currency_numeric = format.numeric.clone();
        count.format = Some(format);

        let texts = page_texts(&render(&report, &data, Parameters::new()).unwrap());
        assert!(!texts.iter().any(|text| text.contains('$')), "symbol shown: {texts:?}");
    }

    #[test]
    fn subreport_margins_do_not_shift_its_content() {
        let mut report = fixture_report("Top5USAsubCanada.rpt");
        let xml = std::fs::read_to_string(synthetic_path("Top5USAsubCanada.xml")).unwrap();
        let data = XmlData::load(&parse(&xml).unwrap(), &report, true).unwrap();
        let without_margins = op_positions(&render(&report, &data, Parameters::new()).unwrap());
        report.subreports[0].report.print_options.margins.left.0 += 1440;
        report.subreports[0].report.print_options.margins.top.0 += 1440;
        let with_margins = op_positions(&render(&report, &data, Parameters::new()).unwrap());
        assert_eq!(with_margins, without_margins);
    }

    #[test]
    fn pdf_has_same_page_count() {
        let document = rendered("Top5USAsubCanada");
        let bytes = pdf_bytes(&document);
        assert!(bytes.starts_with(b"%PDF"));
        assert!(!document.pages.is_empty());
        let count = format!("/Count {}", document.pages.len());
        assert!(bytes.windows(count.len()).any(|window| window == count.as_bytes()), "page count not {count}");
    }

    #[test]
    fn export_to_unwritable_path_fails_without_leftovers() {
        let document = rendered("SportsTeams");
        let path = Path::new("/nonexistent-folder-rpt-viewer/out.pdf");
        assert!(export_pdf(&document, path).unwrap_err().starts_with("Cannot write"));
        assert!(!path.exists());
    }
}



