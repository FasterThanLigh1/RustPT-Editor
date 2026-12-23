//! Edit sessions over the public fixtures (fetched by scripts/fetch-fixtures.sh).

use std::path::{Path, PathBuf};

use rpt_save_spike::inspect::{ObjectInfo, PartListing};
use rpt_save_spike::rpt_file::RptFile;
use rpt_save_spike::sections::Place;
use rpt_save_spike::session::{Command, EditSession, ObjectPosition};
use rpt_save_spike::verify::{self, AllowedChanges, EditedRecord};

fn fixture(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/public").join(name);
    assert!(path.exists(), "missing {}: run scripts/fetch-fixtures.sh", path.display());
    path
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rpt-session-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn listing(session: &EditSession, part: usize) -> PartListing {
    PartListing::of(&session.working().parts[part])
}

fn first_movable(session: &EditSession, part: usize) -> ObjectInfo {
    listing(session, part)
        .objects
        .into_iter()
        .find(|object| EditSession::object_is_movable(object) && object.top + object.height + 30 <= section_height(session, part, object))
        .expect("a movable object with room below it")
}

fn section_height(session: &EditSession, part: usize, object: &ObjectInfo) -> i32 {
    listing(session, part).sections[object.section_index].height
}

fn nudge(object: &ObjectInfo, part: usize, by: i32) -> Command {
    Command::Move { part, objects: vec![ObjectPosition { name: object.name.clone(), left: object.left, top: object.top + by }] }
}

#[test]
fn move_resize_text_formula_then_undo_all_is_byte_identical() {
    let mut session = EditSession::open(&fixture("02_product_catalog.rpt")).unwrap();
    let original = session.working().bytes.clone();
    let object = first_movable(&session, 0);
    session.apply(&nudge(&object, 0, 15)).unwrap();
    session
        .apply(&Command::Resize { part: 0, name: object.name.clone(), left: object.left, top: object.top + 15, width: object.width + 15, height: object.height })
        .unwrap();
    let text_object = listing(&session, 0).objects.into_iter().find(|o| !o.text_runs.is_empty()).unwrap();
    session.apply(&Command::SetText { part: 0, name: text_object.name.clone(), run: 0, text: "Tổng cộng".into() }).unwrap();
    let formula = listing(&session, 0).formulas[0].clone();
    session.apply(&Command::SetFormula { part: 0, formula: formula.name.clone(), text: format!("{}\n// sửa", formula.text) }).unwrap();

    assert!(session.is_dirty());
    let moved = listing(&session, 0).objects.into_iter().find(|o| o.name == object.name).unwrap();
    assert_eq!((moved.top, moved.width), (object.top + 15, object.width + 15));

    for _ in 0..4 {
        session.undo().unwrap();
    }
    assert_eq!(session.working().bytes, original);
    assert!(!session.is_dirty() && !session.can_undo());

    session.redo().unwrap();
    assert_eq!(listing(&session, 0).objects.iter().find(|o| o.name == object.name).unwrap().top, object.top + 15);
    session.apply(&nudge(&object, 0, 30)).unwrap();
    assert!(!session.can_redo());
}

#[test]
fn subreport_edits_change_only_the_subreport_stream() {
    let path = fixture("22_shared_variables.rpt");
    let mut session = EditSession::open(&path).unwrap();
    assert!(session.part_is_editable(1));
    let object = listing(&session, 1).objects.into_iter().find(EditSession::object_is_movable).expect("a movable object");
    let sideways = Command::Move { part: 1, objects: vec![ObjectPosition { name: object.name.clone(), left: object.left + 15, top: object.top }] };
    session.apply(&sideways).unwrap();

    let output = temp_dir("subreport").join("edited.rpt");
    let summary = session.save_as(&output, false).unwrap();
    assert_eq!(summary.parts.len(), 1);
    assert_eq!(summary.parts[0].objects[0].after.left, object.left + 15);

    let before = RptFile::open(&path).unwrap();
    let after = RptFile::open(&output).unwrap();
    let comparison = verify::compare(&before, &after).unwrap();
    let changed: Vec<&str> = comparison.changed_streams().map(|s| s.path.as_str()).collect();
    assert_eq!(changed, [before.parts[1].stream_path.as_str()]);
}

#[test]
fn refused_commands_change_nothing() {
    let mut session = EditSession::open(&fixture("02_product_catalog.rpt")).unwrap();
    let before = session.working().bytes.clone();
    let objects = listing(&session, 0).objects;
    let line = objects.iter().find(|o| o.kind == "Line").unwrap();
    let boxed = objects.iter().find(|o| o.kind == "Box").unwrap();
    let movable = first_movable(&session, 0);
    let text_object = objects.iter().find(|o| !o.text_runs.is_empty()).unwrap();

    let refused = [
        nudge(line, 0, 15),
        nudge(boxed, 0, 15),
        Command::Move { part: 0, objects: vec![ObjectPosition { name: movable.name.clone(), left: -15, top: movable.top }] },
        Command::Move { part: 0, objects: vec![ObjectPosition { name: movable.name.clone(), left: movable.left, top: 100_000 }] },
        Command::Resize { part: 0, name: movable.name.clone(), left: movable.left, top: movable.top, width: 5, height: movable.height },
        Command::SetText { part: 0, name: text_object.name.clone(), run: 0, text: "two\nlines".into() },
        Command::SetText { part: 0, name: text_object.name.clone(), run: 0, text: "nul\0".into() },
        Command::SetText { part: 0, name: text_object.name.clone(), run: 99, text: "x".into() },
        Command::Move { part: 0, objects: vec![ObjectPosition { name: "NoSuchObject".into(), left: 0, top: 0 }] },
    ];
    for command in &refused {
        assert!(session.apply(command).is_err(), "{command:?} was accepted");
    }
    assert_eq!(session.working().bytes, before);
    assert!(!session.can_undo());
}

#[test]
fn save_as_checks_summarises_and_switches_to_the_saved_file() {
    let path = fixture("02_product_catalog.rpt");
    let mut session = EditSession::open(&path).unwrap();
    let object = first_movable(&session, 0);
    session.apply(&nudge(&object, 0, 15)).unwrap();
    session.apply(&nudge(&object, 0, 30)).unwrap();
    let text_object = listing(&session, 0).objects.into_iter().find(|o| !o.text_runs.is_empty()).unwrap();
    session.apply(&Command::SetText { part: 0, name: text_object.name.clone(), run: 0, text: "Tạm".into() }).unwrap();
    session.undo().unwrap();

    let dir = temp_dir("save");
    assert!(session.save_as(&path, true).is_err(), "saving over the open file must be refused");

    let output = dir.join("edited.rpt");
    let summary = session.save_as(&output, false).unwrap();
    assert_eq!(summary.checked_records, 1);
    let changes = &summary.parts[0];
    assert_eq!(changes.objects.len(), 1, "two moves of one object are listed once; the undone text edit is not listed");
    assert_eq!((changes.objects[0].before.top, changes.objects[0].after.top), (object.top, object.top + 30));

    assert_eq!(session.path(), output.as_path());
    assert!(!session.can_undo() && !session.is_dirty());
    let reopened = PartListing::of(&RptFile::open(&output).unwrap().parts[0]);
    assert_eq!(reopened.objects.iter().find(|o| o.name == object.name).unwrap().top, object.top + 30);

    assert!(session.save_as(&dir.join("edited.rpt"), false).is_err(), "an existing file needs confirmation");
}

#[test]
fn save_as_without_edits_keeps_records_identical() {
    let path = fixture("SportsTeams.rpt");
    let mut session = EditSession::open(&path).unwrap();
    let output = temp_dir("noedit").join("same.rpt");
    let summary = session.save_as(&output, false).unwrap();
    assert!(summary.parts.is_empty());
    let comparison = verify::compare(&RptFile::open(&path).unwrap(), &RptFile::open(&output).unwrap()).unwrap();
    assert!(comparison.records_identical());
}

#[test]
fn edits_only_check_allows_edited_records_and_rejects_strays() {
    let path = fixture("02_product_catalog.rpt");
    let original = RptFile::open(&path).unwrap();
    let mut session = EditSession::open(&path).unwrap();
    let object = first_movable(&session, 0);
    session.apply(&nudge(&object, 0, 15)).unwrap();
    let edited_file = RptFile::from_bytes(session.working().bytes.clone()).unwrap();
    let comparison = verify::compare(&original, &edited_file).unwrap();

    let records = object.records.unwrap();
    let position = verify::address_path(&original.parts[0], records.position_record).unwrap();
    let untouched = verify::address_path(&original.parts[0], records.name_record).unwrap();
    let allowed = |edited: &[EditedRecord]| AllowedChanges { edited: edited.to_vec(), rewritten: Vec::new() };
    assert!(verify::expect_edits_only(&comparison, &allowed(std::slice::from_ref(&position))).is_ok());
    assert!(verify::expect_edits_only(&comparison, &allowed(&[position, untouched.clone()])).is_ok(), "an unchanged edited record is fine");
    assert!(verify::expect_edits_only(&comparison, &allowed(&[untouched])).is_err());
}

/// Run with `cargo test --release --test session timing -- --ignored --nocapture`.
#[test]
#[ignore]
fn timing_align_and_undo() {
    let mut session = EditSession::open(&fixture("02_product_catalog.rpt")).unwrap();
    let movable: Vec<ObjectInfo> = listing(&session, 0).objects.into_iter().filter(EditSession::object_is_movable).collect();
    let objects: Vec<ObjectPosition> = movable.iter().map(|o| ObjectPosition { name: o.name.clone(), left: o.left, top: o.top }).collect();
    let started = std::time::Instant::now();
    session.apply(&Command::Move { part: 0, objects: objects.clone() }).unwrap();
    println!("align of {} objects: {:?}", objects.len(), started.elapsed());

    let object = first_movable(&session, 0);
    for step in 0..50 {
        session.apply(&nudge(&object, 0, if step % 2 == 0 { 15 } else { 0 })).unwrap();
    }
    let started = std::time::Instant::now();
    for _ in 0..50 {
        session.undo().unwrap();
    }
    println!("50 undo steps: {:?}", started.elapsed());
}

fn section_state(session: &EditSession, part: usize, name: &str) -> (i32, usize) {
    let listed = listing(session, part);
    let section = listed.sections.iter().find(|section| section.name == name).unwrap();
    let place = listed.sections.iter().filter(|other| other.area == section.area).position(|other| other.name == name).unwrap();
    (section.height, place)
}

fn section_commands() -> Vec<Command> {
    vec![
        Command::MoveSection { part: 0, section: "TSection6".into(), place: Place::Before("TSection5".into()) },
        Command::ResizeSection { part: 0, section: "TSection2".into(), height: 900 },
        Command::ShiftSection { part: 0, section: "TSection2".into(), dy: 60 },
    ]
}

#[test]
fn section_commands_undo_to_the_opened_bytes_and_save_after_redo() {
    let path = fixture("Top5USAsubCanada.rpt");
    let opened = std::fs::read(&path).unwrap();
    let mut session = EditSession::open(&path).unwrap();
    for command in section_commands() {
        session.apply(&command).unwrap();
    }
    // An object edit after a move must still be addressed in the opened file's record order.
    let object = first_movable(&session, 0);
    session.apply(&nudge(&object, 0, 15)).unwrap();
    for _ in 0..4 {
        session.undo().unwrap();
    }
    assert_eq!(session.working().bytes, opened);
    for _ in 0..4 {
        session.redo().unwrap();
    }

    let output = temp_dir("sections").join("sections.rpt");
    let summary = session.save_as(&output, false).unwrap();
    let sections = &summary.parts[0].sections;
    let footer = sections.iter().find(|change| change.name == "TSection2").unwrap();
    assert_eq!((footer.before.height, footer.after.height), (600, 900));
    let moved = sections.iter().find(|change| change.name == "TSection6").unwrap();
    assert_eq!((moved.before.place, moved.after.place), (2, 1));
    assert_eq!(section_state(&session, 0, "TSection6"), (5583, 1));
}

#[test]
fn each_section_command_saves_on_its_own() {
    let path = fixture("Top5USAsubCanada.rpt");
    let dir = temp_dir("each-section");
    for (index, command) in section_commands().into_iter().enumerate() {
        let mut session = EditSession::open(&path).unwrap();
        if let Command::ShiftSection { .. } = command {
            session.apply(&section_commands()[1]).unwrap();
        }
        session.apply(&command).unwrap();
        session.save_as(&dir.join(format!("{index}.rpt")), false).unwrap_or_else(|error| panic!("{command:?}: {error:#}"));
    }
}

#[test]
fn a_section_move_does_not_excuse_an_unrelated_change() {
    let path = fixture("Top5USAsubCanada.rpt");
    let original = RptFile::open(&path).unwrap();
    let mut session = EditSession::open(&path).unwrap();
    session.apply(&section_commands()[0]).unwrap();
    let object = first_movable(&session, 0);
    let stray = rpt_save_spike::edit::move_object(session.working(), "main", &object.name, i64::from(object.left), i64::from(object.top + 15)).unwrap();
    let bytes = rpt_save_spike::save::replace_streams(&session.working().bytes, &stray.replacements).unwrap();
    let comparison = verify::compare(&original, &RptFile::from_bytes(bytes).unwrap()).unwrap();
    let allowed = AllowedChanges { edited: session.edited_records(), rewritten: Vec::new() };
    let error = verify::expect_edits_only(&comparison, &allowed).unwrap_err();
    assert!(error.to_string().contains("ObjectPosition"), "{error:#}");
}
