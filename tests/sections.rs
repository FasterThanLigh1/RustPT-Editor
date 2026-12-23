//! Section height, place and shift on the public fixtures (fetched by scripts/fetch-fixtures.sh).

use std::path::{Path, PathBuf};

use rpt_save_spike::edit::{self, PlannedEdit};
use rpt_save_spike::inspect::PartListing;
use rpt_save_spike::rpt_file::RptFile;
use rpt_save_spike::save::replace_streams;
use rpt_save_spike::sections::{self, Place};
use rpt_save_spike::verify;

const FIXTURES: [&str; 4] = ["02_product_catalog.rpt", "22_shared_variables.rpt", "SportsTeams.rpt", "Top5USAsubCanada.rpt"];

fn fixture(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/public").join(name);
    assert!(path.exists(), "missing {}: run scripts/fetch-fixtures.sh", path.display());
    path
}

fn temp_output(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rpt-sections-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let _ = std::fs::remove_file(&path);
    path
}

/// Plans with `plan`, saves through the checked write path, and returns the re-opened output.
fn save(input: &Path, output: &str, plan: impl FnOnce(&RptFile) -> anyhow::Result<PlannedEdit>) -> anyhow::Result<RptFile> {
    let output = temp_output(output);
    let before = RptFile::open(input)?;
    let result = plan(&before).and_then(|planned| edit::save_edit(input, &before, &planned, &output, false));
    if let Err(error) = result {
        assert!(!output.exists(), "a refused edit left {}", output.display());
        return Err(error);
    }
    RptFile::open(&output)
}

fn listing(file: &RptFile, part: usize) -> PartListing {
    PartListing::of(&file.parts[part])
}

fn section_height(listing: &PartListing, name: &str) -> i32 {
    listing.sections.iter().find(|section| section.name == name).unwrap().height
}

fn section_names(listing: &PartListing) -> Vec<String> {
    listing.sections.iter().map(|section| section.name.clone()).collect()
}

fn is_known_refusal(error: &anyhow::Error) -> bool {
    let message = format!("{error:#}");
    ["above the section it starts in", "shifting only its start would bend it", "can shift"].iter().any(|known| message.contains(known))
}

#[test]
fn every_section_of_every_fixture_resizes_shifts_and_moves() {
    sweep(FIXTURES.into_iter().map(fixture).collect());
}

/// Slow (about 4 minutes): run with `cargo test --test sections -- --ignored`.
#[test]
#[ignore]
fn every_section_of_the_example_resizes_shifts_and_moves() {
    sweep(example().into_iter().collect());
}

/// Every section: resize to its lowest height, shift by one twip, and move to the end of its area.
/// Each must pass the save check or be refused by a stated rule.
fn sweep(inputs: Vec<PathBuf>) {
    let mut refusals = Vec::new();
    for input in inputs {
        let name = input.file_name().unwrap().to_string_lossy().to_string();
        let file = RptFile::open(&input).unwrap();
        for (part_index, part) in file.parts.iter().enumerate() {
            let report = if part_index == 0 { "main".to_string() } else { part.label.clone() };
            let listed = PartListing::of(part);
            for section in &listed.sections {
                let output = format!("{name}-{part_index}-{}", section.name);
                let limits = sections::height_limits(part, &listed, &section.name).unwrap();
                let height = if limits.lowest == section.height { limits.lowest + 15 } else { limits.lowest };
                save(&input, &format!("{output}-resize.rpt"), |file| sections::plan_resize(file, &report, &section.name, height))
                    .unwrap_or_else(|error| panic!("{name} {}: resize: {error:#}", section.name));

                if listed.objects.iter().any(|object| object.section == section.name) {
                    let lowest_top = listed.objects.iter().filter(|object| object.section == section.name).map(|object| object.top).min().unwrap();
                    let dy = if lowest_top > 0 { -1 } else { 1 };
                    match save(&input, &format!("{output}-shift.rpt"), |file| sections::plan_shift(file, &report, &section.name, dy)) {
                        Ok(_) => {}
                        Err(error) if is_known_refusal(&error) => refusals.push(format!("{name} {} shift: {error:#}", section.name)),
                        Err(error) => panic!("{name} {}: shift: {error:#}", section.name),
                    }
                }

                let last_in_area = listed.sections.iter().rfind(|other| other.area == section.area).unwrap();
                if last_in_area.name != section.name {
                    let place = Place::After(last_in_area.name.clone());
                    match save(&input, &format!("{output}-move.rpt"), |file| sections::plan_move(file, &report, &section.name, &place)) {
                        Ok(_) => {}
                        Err(error) if is_known_refusal(&error) => refusals.push(format!("{name} {} move: {error:#}", section.name)),
                        Err(error) => panic!("{name} {}: move: {error:#}", section.name),
                    }
                }
            }
        }
    }
    eprintln!("refused by rule:\n{}", refusals.join("\n"));
}

#[test]
fn resize_grows_a_page_footer_and_refuses_cutting_an_object() {
    let input = fixture("Top5USAsubCanada.rpt");
    let after = save(&input, "grow.rpt", |file| sections::plan_resize(file, "main", "TSection2", 900)).unwrap();
    let before = RptFile::open(&input).unwrap();
    assert_eq!(section_height(&listing(&after, 0), "TSection2"), 900);
    let comparison = verify::compare(&before, &after).unwrap();
    assert_eq!(comparison.records.len(), 1, "{}", verify::render(&comparison, false));

    let error = save(&input, "cut.rpt", |file| sections::plan_resize(file, "main", "TSection2", 400)).err().expect("refused");
    assert!(format!("{error:#}").contains("at least 468 twips"), "{error:#}");
    assert!(save(&input, "negative.rpt", |file| sections::plan_resize(file, "main", "TSection3", -1)).is_err());
}

#[test]
fn shift_moves_text_and_lines_together() {
    let input = fixture("02_product_catalog.rpt");
    let before = RptFile::open(&input).unwrap();
    let old = listing(&before, 0);
    let line = old.objects.iter().find(|object| object.kind == "Line" && object.end_section.as_deref() == Some(object.section.as_str())).unwrap();
    let section = line.section.clone();
    let in_section: Vec<_> = old.objects.iter().filter(|object| object.section == section).collect();
    let room_above = in_section.iter().map(|object| object.top).min().unwrap();
    let lowest_bottom = in_section.iter().map(|object| object.top + object.height).max().unwrap();
    let room_below = section_height(&old, &section) - lowest_bottom;
    let (dy, too_far, room) = if room_above > 0 {
        (-room_above.min(60), -room_above - 1, room_above)
    } else {
        (room_below.min(60), room_below + 1, room_below)
    };
    assert_ne!(dy, 0, "{section} has no room to shift");

    let after = save(&input, "shift.rpt", |file| sections::plan_shift(file, "main", &section, dy)).unwrap();
    let new = listing(&after, 0);
    for was in in_section {
        let now = new.object(&was.name).unwrap();
        assert_eq!((now.left, now.top, now.width, now.height), (was.left, was.top + dy, was.width, was.height), "{}", was.name);
        assert_eq!(now.end_bottom, was.end_bottom.map(|bottom| bottom + dy), "{}", was.name);
    }

    let error = save(&input, "too-far.rpt", |file| sections::plan_shift(file, "main", &section, too_far)).err().expect("refused");
    assert!(format!("{error:#}").contains(&format!("at most {room} twips")), "{error:#}");
}

#[test]
fn shift_refuses_a_box_that_ends_in_another_section() {
    let input = fixture("Top5USAsubCanada.rpt");
    let error = save(&input, "bend.rpt", |file| sections::plan_shift(file, "main", "TSection4", 10)).err().expect("refused");
    assert!(format!("{error:#}").contains("`Box2` ends in section `TSection6`"), "{error:#}");
}

#[test]
fn move_swaps_the_two_report_header_sections_of_a_subreport() {
    let input = fixture("22_shared_variables.rpt");
    let before = RptFile::open(&input).unwrap();
    let report = before.parts[1].label.clone();
    let after = save(&input, "swap.rpt", |file| {
        sections::plan_move(file, &report, "ReportHeaderSection2", &Place::Before("ReportHeaderSection1".into()))
    })
    .unwrap();
    let names = section_names(&listing(&after, 1));
    assert_eq!(names[..2], ["ReportHeaderSection2", "ReportHeaderSection1"]);

    let comparison = verify::compare(&before, &after).unwrap();
    let moved = comparison.records.iter().filter(|record| record.kind == verify::RecordChangeKind::Moved).count();
    assert_eq!(moved, 2, "{}", verify::render(&comparison, false));

    let swapped = temp_output("swap.rpt").with_file_name("swapped.rpt");
    std::fs::write(&swapped, &after.bytes).unwrap();
    let back = save(&swapped, "swap-back.rpt", |file| {
        sections::plan_move(file, &report, "ReportHeaderSection1", &Place::Before("ReportHeaderSection2".into()))
    })
    .unwrap();
    verify::expect_records_identical(&verify::compare(&before, &back).unwrap()).unwrap();
}

#[test]
fn move_keeps_line_ends_by_name_and_refuses_inversions_and_other_areas() {
    let input = fixture("Top5USAsubCanada.rpt");
    let before = RptFile::open(&input).unwrap();
    let after = save(&input, "reorder.rpt", |file| sections::plan_move(file, "main", "TSection6", &Place::Before("TSection5".into()))).unwrap();
    let (old, new) = (listing(&before, 0), listing(&after, 0));
    for was in old.objects.iter().filter(|object| object.end_section.is_some()) {
        assert_eq!(new.object(&was.name).unwrap().end_section, was.end_section, "{}", was.name);
    }

    let inverted = save(&input, "invert.rpt", |file| sections::plan_move(file, "main", "TSection6", &Place::Before("TSection4".into()))).err().expect("refused");
    assert!(format!("{inverted:#}").contains("`Box2` would end in `TSection6`, above the section it starts in"), "{inverted:#}");
    let other_area = save(&input, "area.rpt", |file| sections::plan_move(file, "main", "TSection6", &Place::Before("TSection3".into()))).err().expect("refused");
    assert!(format!("{other_area:#}").contains("one of: TSection4, TSection5"), "{other_area:#}");
    let in_place = save(&input, "noop.rpt", |file| sections::plan_move(file, "main", "TSection4", &Place::Before("TSection5".into()))).err().expect("refused");
    assert!(format!("{in_place:#}").contains("already before TSection5"), "{in_place:#}");
}

#[test]
fn a_move_with_an_unrelated_change_fails_the_check() {
    let input = fixture("22_shared_variables.rpt");
    let before = RptFile::open(&input).unwrap();
    let report = before.parts[1].label.clone();
    let planned = sections::plan_move(&before, &report, "ReportHeaderSection2", &Place::Before("ReportHeaderSection1".into())).unwrap();
    let moved = RptFile::from_bytes(replace_streams(&before.bytes, &planned.replacements).unwrap()).unwrap();
    let stray = edit::move_object(&moved, &report, &listing(&moved, 1).objects[0].name, 0, 0).unwrap();
    let after = RptFile::from_bytes(replace_streams(&moved.bytes, &stray.replacements).unwrap()).unwrap();
    let comparison = verify::compare(&before, &after).unwrap();
    planned.expectation.check(&comparison).unwrap_err();
}

/// The PO's example report, when it is present on this machine.
fn example() -> Option<PathBuf> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("example/d_donthuocb.rpt");
    path.exists().then_some(path)
}

#[test]
fn example_prescription_footer_grows_and_group_headers_swap() {
    let Some(input) = example() else {
        eprintln!("skipped: example/d_donthuocb.rpt is not present");
        return;
    };
    let after = save(&input, "footer.rpt", |file| sections::plan_resize(file, "main", "PageFooterSection1", 900)).unwrap();
    assert_eq!(section_height(&listing(&after, 0), "PageFooterSection1"), 900);
    let after = save(&input, "headers.rpt", |file| {
        sections::plan_move(file, "main", "GroupHeaderSection5", &Place::Before("GroupHeaderSection1".into()))
    })
    .unwrap();
    let names = section_names(&listing(&after, 0));
    let position = |name: &str| names.iter().position(|listed| listed == name).unwrap();
    assert!(position("GroupHeaderSection5") < position("GroupHeaderSection1"));
}
