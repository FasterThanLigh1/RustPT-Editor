//! `rpt scrub`: clear authoring metadata and say plainly what is left to check by hand.

use std::fmt::Write as _;

use anyhow::{Context, Result, bail};
use rpt_reader::Rpt;

use crate::edit::{Expectation, PlannedEdit};
use crate::rpt_file::{RptFile, read_stream};
use crate::save::StreamReplacement;
use crate::verify::{Comparison, RecordChangeKind};

/// The record type holding a re-imported subreport's source path.
pub const REIMPORT_INFO: u16 = 0x0142;
const SUMMARY_INFORMATION: &str = "\u{5}SummaryInformation";

/// Runs rpt-rs's anonymize, then keeps only the streams it changed, spliced into a copy of the
/// input like every other edit (design.md D3, D6).
pub fn scrub(file: &RptFile) -> Result<PlannedEdit> {
    let whole = Rpt::read(file.bytes.as_slice())?;
    let (anonymized, _removed) = whole.anonymize().context("clearing author metadata")?;
    let mut replacements = Vec::new();
    for path in &file.stream_paths {
        let new_bytes = read_stream(&anonymized, path)?;
        if new_bytes != file.stream_bytes(path)? {
            replacements.push(StreamReplacement { stream_path: path.clone(), bytes: new_bytes });
        }
    }
    Ok(PlannedEdit { replacements, expectation: Expectation::ScrubOnly })
}

/// Only `SummaryInformation` and re-import path records may change.
pub fn expect_scrub_only(comparison: &Comparison) -> Result<()> {
    for stream in comparison.changed_streams() {
        let is_contents = stream.path == "Contents" || stream.path.ends_with("/Contents");
        if stream.path != SUMMARY_INFORMATION && !is_contents {
            bail!("scrub changed stream {}, which it must not touch", crate::verify::display_path(&stream.path));
        }
    }
    let reimport_changes: Vec<_> =
        comparison.records.iter().filter(|record| record.rtype() == REIMPORT_INFO).collect();
    for record in &comparison.records {
        let allowed = match record.kind {
            RecordChangeKind::ContentChanged => record.rtype() == REIMPORT_INFO,
            RecordChangeKind::LengthOnly => reimport_changes.iter().any(|target| record.encloses(target)),
            RecordChangeKind::Added | RecordChangeKind::Removed | RecordChangeKind::Moved => false,
        };
        if !allowed {
            bail!("scrub changed a record it must not touch: {}", crate::verify::path_label(record));
        }
    }
    Ok(())
}

/// The manual-check warning, printed on every scrub.
pub fn warning(file: &RptFile) -> String {
    let cached_images = file.count_entries("zlibBLOB");
    let embedded = file.count_entries("Embedding");
    let saved = file.count_entries("SavedRecordsStream");
    let mut out = String::from(
        "warning: scrub cleared author metadata only. Check these by hand before sharing:\n  \
         - static text objects and formula bodies\n",
    );
    let _ = writeln!(out, "  - embedded pictures{}", count_note(embedded, "Embedding storage", "not checked"));
    let _ = writeln!(out, "  - cached images{}", count_note(cached_images, "zlibBLOB stream", "NOT blanked"));
    let _ = writeln!(out, "  - saved data{}", count_note(saved, "SavedRecordsStream stream", "NOT removed"));
    out
}

fn count_note(count: usize, what: &str, status: &str) -> String {
    match count {
        0 => String::new(),
        1 => format!(": this report has 1 {what}, {status}"),
        _ => format!(": this report has {count} {what}s, {status}"),
    }
}
