//! Adding and deleting objects and sections on the public fixtures (fetched by scripts/fetch-fixtures.sh).

use std::path::{Path, PathBuf};

use rpt_reader::StreamId;
use rpt_reader::fields::FieldValue;
use rpt_save_spike::edit::{self, PlannedEdit};
use rpt_save_spike::inspect::{ObjectInfo, PartListing};
use rpt_save_spike::rpt_file::{RptFile, contents_of};
use rpt_save_spike::save::{StreamReplacement, replace_streams};
use rpt_save_spike::session::Bounds;
use rpt_save_spike::{structure, verify};

fn fixture(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/public").join(name);
    assert!(path.exists(), "missing {}: run scripts/fetch-fixtures.sh", path.display());
    path
}

#[test]
fn reencoding_unchanged_logical_bytes_changes_no_record() {
    let before = RptFile::open(&fixture("02_product_catalog.rpt")).unwrap();
    let main = &before.parts[0];
    let logical = main.rpt.stream(&StreamId::Contents).unwrap().logical_bytes().to_vec();
    let reencoded = main.rpt.reencode_contents(&logical).unwrap();
    let replacement = StreamReplacement { stream_path: main.stream_path.clone(), bytes: contents_of(&reencoded).unwrap() };
    let after = RptFile::from_bytes(replace_streams(&before.bytes, &[replacement]).unwrap()).unwrap();
    verify::expect_records_identical(&verify::compare(&before, &after).unwrap()).unwrap();
}

fn temp_output(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rpt-structure-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let _ = std::fs::remove_file(&path);
    path
}

/// Plans with `plan`, saves through the checked write path, and returns the re-opened output.
fn save(input: &str, output: &str, plan: impl FnOnce(&RptFile) -> anyhow::Result<PlannedEdit>) -> anyhow::Result<RptFile> {
    let input = fixture(input);
    let output = temp_output(output);
    let before = RptFile::open(&input)?;
    let planned = plan(&before);
    let result = planned.and_then(|planned| edit::save_edit(&input, &before, &planned, &output, false));
    if let Err(error) = result {
        assert!(!output.exists(), "a refused edit left {}", output.display());
        return Err(error);
    }
    RptFile::open(&output)
}

fn object<'a>(listing: &'a PartListing, name: &str) -> &'a ObjectInfo {
    listing.object(name).unwrap()
}

#[test]
fn duplicate_copies_a_text_object_into_its_section() {
    let after = save("02_product_catalog.rpt", "duplicate.rpt", |file| {
        structure::duplicate(file, "main", "Text3", 1200, 360, None)
    })
    .unwrap();
    let original_file = RptFile::open(&fixture("02_product_catalog.rpt")).unwrap();
    assert_eq!(changed_field(&original_file, &after, 0x008c, "object_count"), (FieldValue::Uint(5), FieldValue::Uint(6)));
    let before = PartListing::of(&original_file.parts[0]);
    let listing = PartListing::of(&after.parts[0]);
    let (original, copy) = (object(&before, "Text3"), object(&listing, "Text11"));
    assert_eq!((copy.section.as_str(), copy.left, copy.top), ("Section1", 1200, 360));
    assert_eq!((copy.width, copy.height), (original.width, original.height));
    assert_eq!(copy.text_runs[0].text, original.text_runs[0].text);
    assert!(copy.records.is_some(), "the copy can be moved and resized like any other object");
    assert_eq!(listing.objects.len(), before.objects.len() + 1);
}

#[test]
fn duplicate_refusals_write_no_file() {
    let refusals: [(&str, i32, Option<&str>, &str); 5] = [
        ("Text1", 0, None, "field heading"),
        ("sku1", 0, None, "only text objects"),
        ("NoSuchObject", 0, None, "no object named"),
        ("Text3", 0, Some("Text4"), "already used"),
        ("Text3", 1000, None, "would leave its section"),
    ];
    for (object, top, name, message) in refusals {
        let error = save("02_product_catalog.rpt", "refused.rpt", |file| structure::duplicate(file, "main", object, 0, top, name))
            .err()
            .unwrap_or_else(|| panic!("{object} was not refused"));
        assert!(format!("{error:#}").contains(message), "{object}: {error:#}");
    }
}

#[test]
fn structure_check_rejects_a_change_it_did_not_expect() {
    let before = RptFile::open(&fixture("02_product_catalog.rpt")).unwrap();
    let planned = structure::duplicate(&before, "main", "Text3", 1200, 360, None).unwrap();
    let after = RptFile::from_bytes(replace_streams(&before.bytes, &planned.replacements).unwrap()).unwrap();
    let comparison = verify::compare(&before, &after).unwrap();
    planned.expectation.check(&comparison).unwrap();
    assert!(verify::expect_structure(&comparison, "Contents", 11, 0).is_err(), "one record too few");
    let moved = edit::move_object(&before, "main", "Text3", 1300, 120).unwrap();
    let moved_after = RptFile::from_bytes(replace_streams(&before.bytes, &moved.replacements).unwrap()).unwrap();
    let moved_comparison = verify::compare(&before, &moved_after).unwrap();
    assert!(verify::expect_structure(&moved_comparison, "Contents", 12, 0).is_err(), "nothing was added");
}

fn bounds(left: i32, top: i32, width: i32, height: i32) -> Bounds {
    Bounds { left, top, width, height }
}

#[test]
fn add_text_places_vietnamese_text_in_another_section() {
    let text = "Tổng cộng: đơn hàng";
    let after = save("02_product_catalog.rpt", "add-text.rpt", |file| {
        structure::add_text(file, "main", "Section3", bounds(4000, 30, 2880, 240), text, Some("TotalLabel"))
    })
    .unwrap();
    let listing = PartListing::of(&after.parts[0]);
    let added = object(&listing, "TotalLabel");
    assert_eq!((added.section.as_str(), added.kind), ("Section3", "Text"));
    assert_eq!((added.left, added.top, added.width, added.height), (4000, 30, 2880, 240));
    assert_eq!(added.text_runs.len(), 1);
    assert_eq!(added.text_runs[0].text, text);
    let template_font = object(&listing, "Text6").font.clone().unwrap();
    let font = added.font.clone().unwrap();
    assert_eq!((font.face, font.points), (template_font.face, template_font.points));
}

#[test]
fn add_text_refusals_write_no_file() {
    let cases: [(&str, &str, Bounds, &str, &str); 4] = [
        ("22_shared_variables.rpt", "DetailSection1", bounds(0, 0, 1000, 200), "Total", "no text object to copy"),
        ("02_product_catalog.rpt", "Section3", bounds(0, 100, 1000, 240), "Total", "would leave its section"),
        ("02_product_catalog.rpt", "Section3", bounds(0, 0, 1000, 240), "two\nlines", "line break"),
        ("02_product_catalog.rpt", "NoSuchSection", bounds(0, 0, 1000, 240), "Total", "no section named"),
    ];
    for (input, section, placement, text, message) in cases {
        let error = save(input, "refused-text.rpt", |file| structure::add_text(file, "main", section, placement, text, None))
            .err()
            .unwrap_or_else(|| panic!("{input} {section} was not refused"));
        assert!(format!("{error:#}").contains(message), "{input} {section}: {error:#}");
    }
}

fn database_field_names(file: &RptFile) -> Vec<String> {
    file.parts[0].rpt.report().data_definition.field_definitions.iter().map(|definition| definition.name.clone()).collect()
}

#[test]
fn add_field_binds_database_fields_of_different_types() {
    let original = RptFile::open(&fixture("02_product_catalog.rpt")).unwrap();
    let cases = [
        ("Section3", "product.sku", bounds(4000, 0, 1050, 240), "sku2"),
        ("Section4", "product.unit_price", bounds(3000, 30, 1200, 240), "unit_price1"),
    ];
    for (section, field, placement, expected_name) in cases {
        let after = save("02_product_catalog.rpt", "add-field.rpt", |file| {
            structure::add_field(file, "main", section, field, placement, None)
        })
        .unwrap();
        let listing = PartListing::of(&after.parts[0]);
        let added = object(&listing, expected_name);
        assert_eq!((added.section.as_str(), added.kind), (section, "Field"));
        assert_eq!((added.left, added.top, added.width, added.height), (placement.left, placement.top, placement.width, placement.height));
        assert_eq!(added.source.as_deref(), Some(format!("{{{field}}}").as_str()));
        assert_eq!(database_field_names(&after), database_field_names(&original), "field definitions unchanged");
    }
}

#[test]
fn add_field_refusals_write_no_file() {
    let cases = [
        ("product.nope", "choose one of: cat_class.name"),
        ("product.image", "not a database field this report already uses"),
    ];
    for (field, message) in cases {
        let error = save("02_product_catalog.rpt", "refused-field.rpt", |file| {
            structure::add_field(file, "main", "Section3", field, bounds(0, 0, 1000, 240), None)
        })
        .err()
        .unwrap_or_else(|| panic!("{field} was not refused"));
        assert!(format!("{error:#}").contains(message), "{field}: {error:#}");
    }
}

/// The `(before, after)` value of `field` in the one changed record of `rtype`.
fn changed_field(before: &RptFile, after: &RptFile, rtype: u16, field: &str) -> (FieldValue, FieldValue) {
    let comparison = verify::compare(before, after).unwrap();
    let changes: Vec<_> = comparison.records.iter().filter(|record| record.rtype() == rtype).collect();
    let [change] = changes.as_slice() else { panic!("expected one change in {rtype:#06x}, found {}", changes.len()) };
    let difference = change.fields.iter().find(|difference| difference.name == field).unwrap();
    (difference.before.clone(), difference.after.clone())
}

#[test]
fn delete_removes_each_supported_kind() {
    let original = RptFile::open(&fixture("02_product_catalog.rpt")).unwrap();
    for name in ["Text4", "Text2", "ReportTitle1", "Box1", "Line1"] {
        let after = save("02_product_catalog.rpt", "delete.rpt", |file| structure::delete(file, "main", name)).unwrap();
        let listing = PartListing::of(&after.parts[0]);
        assert!(listing.object(name).is_err(), "{name} is still listed");
        let (count_before, count_after) = changed_field(&original, &after, 0x008c, "object_count");
        let (FieldValue::Uint(old), FieldValue::Uint(new)) = (count_before, count_after) else { panic!("object_count is not a count") };
        assert_eq!(new + 1, old, "{name}");
    }
}

#[test]
fn deleting_a_heading_takes_its_link_and_frees_the_field() {
    let after = save("02_product_catalog.rpt", "delete-heading.rpt", |file| structure::delete(file, "main", "Text2")).unwrap();
    let path = temp_output("delete-heading.rpt");
    let again = edit::save_edit(&path, &after, &structure::delete(&after, "main", "sku1").unwrap(), &temp_output("delete-sku.rpt"), false);
    again.unwrap();
}

#[test]
fn delete_refusals_write_no_file() {
    let cases = [
        ("02_product_catalog.rpt", "sku1", "field heading `Text2`"),
        ("02_product_catalog.rpt", "Picture3", "Picture object"),
        ("02_product_catalog.rpt", "NoSuchObject", "no object named"),
        ("22_shared_variables.rpt", "Subreport1", "Subreport object"),
    ];
    for (input, name, message) in cases {
        let error = save(input, "refused-delete.rpt", |file| structure::delete(file, "main", name))
            .err()
            .unwrap_or_else(|| panic!("{name} was not refused"));
        assert!(format!("{error:#}").contains(message), "{name}: {error:#}");
    }
}

fn ends(listing: &PartListing) -> Vec<(String, String)> {
    listing.objects.iter().filter_map(|object| Some((object.name.clone(), object.end_section.clone()?))).collect()
}

#[test]
fn add_section_keeps_every_object_and_box_in_place() {
    let cases = [
        ("02_product_catalog.rpt", "main", 0, "Section3", "Section6"),
        ("22_shared_variables.rpt", "InvoiceAccSub", 1, "ReportHeaderSection1", "Section1"),
    ];
    for (input, report, part, after_section, new_name) in cases {
        let original = PartListing::of(&RptFile::open(&fixture(input)).unwrap().parts[part]);
        let after = save(input, "add-section.rpt", |file| structure::add_section(file, report, after_section, 300, None)).unwrap();
        let listing = PartListing::of(&after.parts[part]);
        let position = listing.sections.iter().position(|section| section.name == new_name).expect("new section listed");
        assert_eq!(listing.sections[position - 1].name, after_section);
        assert_eq!(listing.sections[position].kind, listing.sections[position - 1].kind);
        assert_eq!(listing.sections[position].height, 300);
        assert!(listing.objects.iter().all(|object| object.section != new_name), "the new section is empty");
        assert_eq!(ends(&listing), ends(&original), "{input}: every line and box ends where it did");
    }
    let detail = save("02_product_catalog.rpt", "add-section-ends.rpt", |file| structure::add_section(file, "main", "Section3", 300, None)).unwrap();
    assert!(ends(&PartListing::of(&detail.parts[0])).contains(&("Line3".to_string(), "Section5".to_string())));
}

#[test]
fn add_section_refusals_write_no_file() {
    let cases = [
        ("NoSuchSection", 300, None, "no section named"),
        ("Section3", 10, None, "at least 15 twips"),
        ("Section3", 300, Some("Section1"), "already used"),
    ];
    for (after_section, height, name, message) in cases {
        let error = save("02_product_catalog.rpt", "refused-section.rpt", |file| {
            structure::add_section(file, "main", after_section, height, name)
        })
        .err()
        .unwrap_or_else(|| panic!("{after_section} was not refused"));
        assert!(format!("{error:#}").contains(message), "{after_section}: {error:#}");
    }
}
