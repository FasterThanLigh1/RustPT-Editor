//! Adding and deleting lines of a text object, and its line spacing, on the public fixtures.

use std::path::{Path, PathBuf};

use rpt_save_spike::edit::{self, PlannedEdit};
use rpt_save_spike::inspect::{ObjectInfo, PartListing};
use rpt_save_spike::lines;
use rpt_save_spike::rpt_file::RptFile;
use rpt_save_spike::session::{Command, EditSession, ObjectPosition};
use rpt_save_spike::verify;

fn fixture(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/public").join(name);
    assert!(path.exists(), "missing {}: run scripts/fetch-fixtures.sh", path.display());
    path
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rpt-lines-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn object(file: &RptFile, name: &str) -> ObjectInfo {
    PartListing::of(&file.parts[0]).object(name).unwrap().clone()
}

fn texts(object: &ObjectInfo) -> Vec<Vec<String>> {
    object.lines.iter().map(|line| line.texts.clone()).collect()
}

/// Saves `plan` from `input` through the checked write path and re-opens the output.
fn save(input: &Path, output: &Path, plan: impl FnOnce(&RptFile) -> anyhow::Result<PlannedEdit>) -> anyhow::Result<RptFile> {
    let before = RptFile::open(input)?;
    let planned = plan(&before)?;
    edit::save_edit(input, &before, &planned, output, false)?;
    RptFile::open(output)
}

#[test]
fn add_then_delete_a_line_and_set_spacing_round_trip_through_the_cli_plans() {
    let input = fixture("02_product_catalog.rpt");
    let dir = temp_dir("plans");
    let added = save(&input, &dir.join("added.rpt"), |file| lines::plan_add_line(file, "main", "Text3", 0, "Dòng hai")).unwrap();
    let text3 = object(&added, "Text3");
    assert_eq!(texts(&text3), [vec!["MERIDIAN GLOBAL LOGISTICS".to_string()], vec!["Dòng hai".to_string()]]);
    assert_eq!(text3.lines[1].spacing, text3.lines[0].spacing, "the new line copies the spacing");

    let deleted = save(&dir.join("added.rpt"), &dir.join("deleted.rpt"), |file| lines::plan_delete_line(file, "main", "Text3", 1)).unwrap();
    let comparison = verify::compare(&RptFile::open(&input).unwrap(), &deleted).unwrap();
    assert!(comparison.records_identical(), "{}", verify::render(&comparison, false));

    let spaced = save(&input, &dir.join("spaced.rpt"), |file| lines::plan_line_spacing(file, "main", "Text3", 1.5)).unwrap();
    assert_eq!(object(&spaced, "Text3").lines[0].spacing, Some(0x0001_8000));
    let single = save(&dir.join("spaced.rpt"), &dir.join("single.rpt"), |file| lines::plan_line_spacing(file, "main", "Text3", 1.0)).unwrap();
    assert!(verify::compare(&RptFile::open(&input).unwrap(), &single).unwrap().records_identical());
}

#[test]
fn line_commands_refuse_what_they_cannot_do() {
    let file = RptFile::open(&fixture("02_product_catalog.rpt")).unwrap();
    let refusals = [
        (lines::plan_add_line(&file, "main", "Text3", 1, "x").err(), "no line 2"),
        (lines::plan_add_line(&file, "main", "Text3", 0, "").err(), "needs some text"),
        (lines::plan_add_line(&file, "main", "Text3", 0, "a\nb").err(), "line break"),
        (lines::plan_add_line(&file, "main", "sku1", 0, "x").err(), "only text objects"),
        (lines::plan_delete_line(&file, "main", "Text3", 0).err(), "only one line"),
        (lines::plan_line_spacing(&file, "main", "Text3", 1.0).err(), "already has"),
        (lines::plan_line_spacing(&file, "main", "Text3", 0.0).err(), "positive number"),
        (lines::plan_line_spacing(&file, "main", "Text3", f64::NAN).err(), "positive number"),
    ];
    for (error, expected) in refusals {
        let message = format!("{:#}", error.expect(expected));
        assert!(message.contains(expected), "{message}");
    }
}

#[test]
fn a_session_saves_line_edits_with_later_edits_after_them_and_undoes_to_the_opened_bytes() {
    let path = fixture("02_product_catalog.rpt");
    let original = std::fs::read(&path).unwrap();
    let mut session = EditSession::open(&path).unwrap();
    let commands = [
        Command::AddLine { part: 0, name: "Text3".into(), after: 0, text: "Hai".into() },
        Command::AddLine { part: 0, name: "Text3".into(), after: 1, text: "Ba".into() },
        Command::SetText { part: 0, name: "Text3".into(), run: 1, text: "Hai sửa".into() },
        Command::DeleteLine { part: 0, name: "Text3".into(), line: 2 },
        Command::SetLineSpacing { part: 0, name: "Text3".into(), multiple: 1.25 },
    ];
    for command in &commands {
        session.apply(command).unwrap();
    }
    // An object stored after Text3, so its record indexes shifted.
    let later = PartListing::of(&session.working().parts[0]).objects.into_iter().rfind(EditSession::object_is_movable).unwrap();
    session.apply(&Command::Move { part: 0, objects: vec![ObjectPosition { name: later.name.clone(), left: later.left + 15, top: later.top }] }).unwrap();
    assert_eq!(texts(&object(session.working(), "Text3")), [vec!["MERIDIAN GLOBAL LOGISTICS".to_string()], vec!["Hai sửa".to_string()]]);

    let changes = session.changes();
    let text3 = changes[0].objects.iter().find(|change| change.name == "Text3").unwrap();
    assert_eq!((text3.lines_before, text3.lines_after, text3.spacing_after), (1, 2, Some(1.25)));

    let dir = temp_dir("session");
    session.save_as(&dir.join("saved.rpt"), false).unwrap();
    let mut session = EditSession::open(&path).unwrap();
    for command in &commands {
        session.apply(command).unwrap();
    }
    for _ in &commands {
        session.undo().unwrap();
    }
    assert_eq!(session.working().bytes, original);
}

#[test]
fn a_line_edit_does_not_excuse_changes_in_other_objects() {
    let path = fixture("02_product_catalog.rpt");
    let original = RptFile::open(&path).unwrap();
    let mut session = EditSession::open(&path).unwrap();
    session.apply(&Command::AddLine { part: 0, name: "Text3".into(), after: 0, text: "Hai".into() }).unwrap();
    let stray = edit::set_text(session.working(), "main", "Text4", 0, "lạc").unwrap();
    let bytes = rpt_save_spike::save::replace_streams(&session.working().bytes, &stray.replacements).unwrap();
    let after = RptFile::from_bytes(bytes).unwrap();
    let comparison = verify::compare(&original, &after).unwrap();
    let rewritten = verify::RewrittenRun::of(&original.parts[0], &after.parts[0], "Text3").into_iter().collect();
    let allowed = verify::AllowedChanges { edited: session.edited_records(), rewritten };
    assert!(verify::expect_edits_only(&comparison, &allowed).is_err());
}

#[test]
fn the_example_report_adds_and_deletes_lines_around_an_embedded_field() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("example/d_donthuocb.rpt");
    if !path.exists() {
        eprintln!("skipped: example/d_donthuocb.rpt is not present");
        return;
    }
    let dir = temp_dir("example");
    let added = save(&path, &dir.join("added.rpt"), |file| lines::plan_add_line(file, "main", "Text32", 3, "Dòng mới")).unwrap();
    let text32 = object(&added, "Text32");
    assert_eq!((text32.lines.len(), text32.lines[4].fields, text32.lines[3].fields), (6, 0, 1), "the new plain line follows the field line");
    let deleted = save(&path, &dir.join("deleted.rpt"), |file| lines::plan_delete_line(file, "main", "Text32", 3)).unwrap();
    assert!(object(&deleted, "Text32").lines.iter().all(|line| line.fields == 0));
}
