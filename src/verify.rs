//! Comparing two `.rpt` files stream by stream and, for `Contents` streams, record by record.

use std::fmt::Write as _;
use std::ops::Range;

use anyhow::{Result, bail};
use rpt_reader::fields::{self, FieldValue};
use rpt_reader::raw::{Dialect, RecordNode};
use rpt_reader::StreamId;

use crate::inspect::RecordAddress;
use crate::rpt_file::{ReportPart, RptFile};
use crate::structure::{self, SectionRun, section_runs};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamChangeKind {
    Added,
    Removed,
    Changed,
    /// The bytes differ but every decoded record is identical (deflate output is not canonical).
    ReencodedIdentical,
}

#[derive(Debug, Clone)]
pub struct StreamChange {
    pub path: String,
    pub kind: StreamChangeKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordChangeKind {
    Added,
    Removed,
    ContentChanged,
    /// Only the record's length field differs, because a record nested in it grew or shrank.
    LengthOnly,
    /// A section's band record whose place among its area's sections changed; its run is
    /// compared record by record at the new place (design.md D5).
    Moved,
}

/// One step of a record path: the record's index among its siblings, and its type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordStep {
    pub index: usize,
    pub rtype: u16,
}

#[derive(Debug, Clone)]
pub struct FieldDifference {
    pub name: String,
    pub before: FieldValue,
    pub after: FieldValue,
}

#[derive(Debug, Clone)]
pub struct RecordChange {
    pub report: String,
    pub stream_path: String,
    pub path: Vec<RecordStep>,
    pub kind: RecordChangeKind,
    pub fields: Vec<FieldDifference>,
}

impl RecordChange {
    pub fn rtype(&self) -> u16 {
        self.path.last().map(|step| step.rtype).unwrap_or_default()
    }

    pub fn encloses(&self, other: &RecordChange) -> bool {
        self.stream_path == other.stream_path
            && self.path.len() < other.path.len()
            && other.path.starts_with(&self.path)
    }
}

#[derive(Debug, Default)]
pub struct Comparison {
    pub streams: Vec<StreamChange>,
    pub records: Vec<RecordChange>,
}

impl Comparison {
    /// No record differs and no stream differs except by re-encoding.
    pub fn records_identical(&self) -> bool {
        self.records.is_empty()
            && self.streams.iter().all(|stream| stream.kind == StreamChangeKind::ReencodedIdentical)
    }

    pub fn changed_streams(&self) -> impl Iterator<Item = &StreamChange> {
        self.streams.iter().filter(|stream| stream.kind != StreamChangeKind::ReencodedIdentical)
    }
}

pub fn compare(before: &RptFile, after: &RptFile) -> Result<Comparison> {
    let mut comparison = Comparison::default();
    for path in &before.stream_paths {
        if !after.stream_paths.contains(path) {
            comparison.streams.push(StreamChange { path: path.clone(), kind: StreamChangeKind::Removed });
            continue;
        }
        if before.stream_bytes(path)? == after.stream_bytes(path)? {
            continue;
        }
        let kind = match (find_part(before, path), find_part(after, path)) {
            (Some(old), Some(new)) => {
                let changes = compare_parts(old, new);
                let kind = if changes.is_empty() {
                    StreamChangeKind::ReencodedIdentical
                } else {
                    StreamChangeKind::Changed
                };
                comparison.records.extend(changes);
                kind
            }
            _ => StreamChangeKind::Changed,
        };
        comparison.streams.push(StreamChange { path: path.clone(), kind });
    }
    for path in after.stream_paths.iter().filter(|path| !before.stream_paths.contains(path)) {
        comparison.streams.push(StreamChange { path: path.clone(), kind: StreamChangeKind::Added });
    }
    Ok(comparison)
}

/// Roundtrip and grow-then-shrink-back must leave every decoded record as it was.
pub fn expect_records_identical(comparison: &Comparison) -> Result<()> {
    if !comparison.records_identical() {
        bail!("expected no record changes, found: {}", summarize(comparison));
    }
    Ok(())
}

/// An edit must change exactly one record of `rtype` in `stream_path`; every other changed record
/// must enclose it and differ only in its length field (design.md D5).
pub fn expect_single_edit(comparison: &Comparison, stream_path: &str, rtype: u16) -> Result<()> {
    let changed_streams: Vec<&StreamChange> = comparison.changed_streams().collect();
    if changed_streams.len() != 1 || changed_streams[0].path != stream_path {
        bail!("expected only {stream_path} to change, found: {}", summarize(comparison));
    }
    let content_changes: Vec<&RecordChange> = comparison
        .records
        .iter()
        .filter(|record| record.kind != RecordChangeKind::LengthOnly)
        .collect();
    let [target] = content_changes.as_slice() else {
        bail!("expected exactly one record content change, found: {}", summarize(comparison));
    };
    if target.kind != RecordChangeKind::ContentChanged || target.rtype() != rtype {
        bail!("expected a content change in record type {rtype:#06x}, found: {}", summarize(comparison));
    }
    let stray = comparison
        .records
        .iter()
        .filter(|record| record.kind == RecordChangeKind::LengthOnly)
        .find(|record| !record.encloses(target));
    if let Some(stray) = stray {
        bail!("length changed in a record that does not enclose the edit: {}", path_label(stray));
    }
    Ok(())
}

/// Record types an add or delete may change in place: names, positions, text, data sources,
/// counts, section codes and end sections (design.md D3).
const STRUCTURE_EDITED: [u16; 8] = [0x009e, 0x00be, 0x00c2, 0x009f, 0x008c, 0x008a, 0x009d, 0x00a9];

/// An add or delete must add or remove exactly the expected number of top-level records in
/// `stream_path`, change content only in [`STRUCTURE_EDITED`] records, and change lengths only in
/// records enclosing those (design.md D6).
pub fn expect_structure(comparison: &Comparison, stream_path: &str, added: usize, removed: usize) -> Result<()> {
    let changed_streams: Vec<&StreamChange> = comparison.changed_streams().collect();
    if changed_streams.len() != 1 || changed_streams[0].path != stream_path {
        bail!("expected only {stream_path} to change, found: {}", summarize(comparison));
    }
    let count = |kind: RecordChangeKind| comparison.records.iter().filter(|record| record.kind == kind).count();
    let nested = comparison
        .records
        .iter()
        .find(|record| matches!(record.kind, RecordChangeKind::Added | RecordChangeKind::Removed) && record.path.len() != 1);
    if let Some(nested) = nested {
        bail!("a nested record was added or removed: {}", path_label(nested));
    }
    if let Some(moved) = comparison.records.iter().find(|record| record.kind == RecordChangeKind::Moved) {
        bail!("a section moved: {}", path_label(moved));
    }
    if count(RecordChangeKind::Added) != added || count(RecordChangeKind::Removed) != removed {
        bail!("expected {added} added and {removed} removed top-level records, found: {}", summarize(comparison));
    }
    let edits: Vec<&RecordChange> =
        comparison.records.iter().filter(|record| record.kind == RecordChangeKind::ContentChanged).collect();
    if let Some(stray) = edits.iter().find(|record| !STRUCTURE_EDITED.contains(&record.rtype())) {
        bail!("content changed in a record the operation does not edit: {}", path_label(stray));
    }
    let stray_length = comparison
        .records
        .iter()
        .filter(|record| record.kind == RecordChangeKind::LengthOnly)
        .find(|record| !edits.iter().any(|edit| record.encloses(edit)));
    if let Some(stray) = stray_length {
        bail!("length changed in a record that does not enclose an edit: {}", path_label(stray));
    }
    Ok(())
}

/// A record edited in a session: its stream and its path in the record tree.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EditedRecord {
    pub stream_path: String,
    pub path: Vec<(usize, u16)>,
}

/// The tree path of the record at `address`, numbering records per type in pre-order as
/// [`inspect`](crate::inspect) does.
pub fn address_path(part: &ReportPart, address: RecordAddress) -> Option<EditedRecord> {
    let stream = part.rpt.stream(&StreamId::Contents)?;
    let mut seen = 0;
    let path = find_nth(&stream.record_tree(), address, &mut seen, &mut Vec::new())?;
    Some(EditedRecord { stream_path: part.stream_path.clone(), path })
}

fn find_nth(nodes: &[RecordNode], address: RecordAddress, seen: &mut usize, parent: &mut Vec<(usize, u16)>) -> Option<Vec<(usize, u16)>> {
    for (index, node) in nodes.iter().enumerate() {
        parent.push((index, node.rtype));
        if node.rtype == address.rtype {
            if *seen == address.nth {
                return Some(parent.clone());
            }
            *seen += 1;
        }
        if let Some(found) = find_nth(&node.children, address, seen, parent) {
            return Some(found);
        }
        parent.pop();
    }
    None
}

fn same_record(change: &RecordChange, edited: &EditedRecord) -> bool {
    change.stream_path == edited.stream_path
        && change.path.len() == edited.path.len()
        && change.path.iter().zip(&edited.path).all(|(step, (index, rtype))| step.index == *index && step.rtype == *rtype)
}

fn encloses_edited(change: &RecordChange, edited: &EditedRecord) -> bool {
    change.stream_path == edited.stream_path
        && change.path.len() < edited.path.len()
        && change.path.iter().zip(&edited.path).all(|(step, (index, rtype))| step.index == *index && step.rtype == *rtype)
}

/// The top-level records of one text object, before and after edits that added or removed its
/// lines; any change inside them is accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewrittenRun {
    pub stream_path: String,
    pub before: Range<usize>,
    pub after: Range<usize>,
}

impl RewrittenRun {
    /// `object`'s run in both parts, or `None` when either part lacks it.
    pub fn of(before: &ReportPart, after: &ReportPart, object: &str) -> Option<RewrittenRun> {
        let run = |part: &ReportPart| {
            let stream = part.rpt.stream(&StreamId::Contents)?;
            let run = structure::object_run(&stream.record_tree(), stream.logical_bytes(), object).ok()?;
            Some(run.first..run.last + 1)
        };
        Some(RewrittenRun { stream_path: before.stream_path.clone(), before: run(before)?, after: run(after)? })
    }

    fn holds(&self, change: &RecordChange) -> bool {
        let Some(top) = change.path.first() else {
            return false;
        };
        let range = if change.kind == RecordChangeKind::Added { &self.after } else { &self.before };
        change.stream_path == self.stream_path && change.kind != RecordChangeKind::Moved && range.contains(&top.index)
    }
}

/// What a save may change: the edited records, and whole runs of text objects whose lines changed.
#[derive(Debug, Clone, Default)]
pub struct AllowedChanges {
    pub edited: Vec<EditedRecord>,
    pub rewritten: Vec<RewrittenRun>,
}

/// A session's save may change only records it edited, plus the length fields of the records
/// enclosing them, plus anything inside a rewritten run. Edited records that end up unchanged are fine.
pub fn expect_edits_only(comparison: &Comparison, allowed: &AllowedChanges) -> Result<()> {
    let AllowedChanges { edited, rewritten } = allowed;
    for stream in comparison.changed_streams() {
        let edited_stream = edited.iter().any(|record| record.stream_path == stream.path);
        if stream.kind != StreamChangeKind::Changed || !edited_stream {
            bail!("stream {} changed but was not edited: {}", display_path(&stream.path), summarize(comparison));
        }
    }
    for change in &comparison.records {
        let allowed = rewritten.iter().any(|run| run.holds(change))
            || match change.kind {
                RecordChangeKind::ContentChanged | RecordChangeKind::Moved => edited.iter().any(|record| same_record(change, record)),
                RecordChangeKind::LengthOnly => edited.iter().any(|record| encloses_edited(change, record)),
                RecordChangeKind::Added | RecordChangeKind::Removed => false,
            };
        if !allowed {
            bail!("unexpected change in a record that was not edited: {} ({:?})", path_label(change), change.kind);
        }
    }
    Ok(())
}

/// A stream path for people: OLE property streams start with an invisible `\u{5}`.
pub fn display_path(path: &str) -> String {
    path.chars().filter(|character| !character.is_control()).collect()
}

fn find_part<'a>(file: &'a RptFile, stream_path: &str) -> Option<&'a ReportPart> {
    file.parts.iter().find(|part| part.stream_path == stream_path)
}

fn compare_parts(before: &ReportPart, after: &ReportPart) -> Vec<RecordChange> {
    let (Some(old), Some(new)) =
        (before.rpt.stream(&StreamId::Contents), after.rpt.stream(&StreamId::Contents))
    else {
        return Vec::new();
    };
    let (old_roots, new_roots) = (old.record_tree(), new.record_tree());
    let order = section_order(&old_roots, old.logical_bytes(), &new_roots, new.logical_bytes());
    let mut walk = TreeDiff {
        report: before.label.clone(),
        stream_path: before.stream_path.clone(),
        before: old.logical_bytes(),
        after: new.logical_bytes(),
        changes: Vec::new(),
    };
    match order {
        Some(order) => {
            for (index, rtype) in moved_bands(&old_roots, old.logical_bytes(), &new_roots, new.logical_bytes()) {
                walk.push(vec![RecordStep { index, rtype }], RecordChangeKind::Moved, Vec::new());
            }
            let reordered: Vec<RecordNode> = order.iter().map(|&index| new_roots[index].clone()).collect();
            walk.children(&old_roots, &reordered, &[]);
        }
        None => walk.children(&old_roots, &new_roots, &[]),
    }
    walk.changes
}

/// For each top-level record of `before`, the index of the same record in `after`, when `after`
/// holds the same records with whole section runs reordered. `None` when nothing was reordered or
/// the runs do not pair up by section name.
fn section_order(before: &[RecordNode], before_bytes: &[u8], after: &[RecordNode], after_bytes: &[u8]) -> Option<Vec<usize>> {
    if before.len() != after.len() {
        return None;
    }
    let old_runs = section_runs(before, before_bytes);
    let new_runs = section_runs(after, after_bytes);
    let names_unique = new_runs.iter().enumerate().all(|(i, (name, _))| new_runs[..i].iter().all(|(other, _)| other != name));
    if old_runs.len() != new_runs.len() || !names_unique {
        return None;
    }
    let mut in_new_run = vec![false; after.len()];
    for (_, section) in &new_runs {
        in_new_run[section.run.first..=section.run.last].fill(true);
    }
    let mut lone_records = (0..after.len()).filter(|&index| !in_new_run[index]);
    let mut order = Vec::with_capacity(before.len());
    let mut index = 0;
    while index < before.len() {
        match old_runs.iter().find(|(_, section)| section.run.first == index) {
            Some((name, old)) => {
                let (_, new) = new_runs.iter().find(|(other, _)| other == name)?;
                if new.run.record_count() != old.run.record_count() {
                    return None;
                }
                order.extend(new.run.first..=new.run.last);
                index = old.run.last + 1;
            }
            None => {
                order.push(lone_records.next()?);
                index += 1;
            }
        }
    }
    let reordered = order.iter().enumerate().any(|(old, &new)| old != new);
    reordered.then_some(order)
}

/// The band records, as `before` root indexes, of the sections whose area or place in it changed.
/// Only meaningful when [`section_order`] found a pure reorder, so area records keep their indexes.
fn moved_bands(before: &[RecordNode], before_bytes: &[u8], after: &[RecordNode], after_bytes: &[u8]) -> Vec<(usize, u16)> {
    let places = |runs: &[(String, SectionRun)]| -> Vec<(String, usize, usize)> {
        runs.iter()
            .map(|(name, section)| {
                let place = runs.iter().filter(|(_, other)| other.area == section.area && other.run.first < section.run.first).count();
                (name.clone(), section.area, place)
            })
            .collect()
    };
    let old_runs = section_runs(before, before_bytes);
    let new_places = places(&section_runs(after, after_bytes));
    old_runs
        .iter()
        .zip(places(&old_runs))
        .filter(|(_, (name, area, place))| {
            new_places.iter().any(|(other, new_area, new_place)| other == name && (new_area, new_place) != (area, place))
        })
        .map(|((_, section), _)| (section.run.first, before[section.run.first].rtype))
        .collect()
}

/// `edited`, given as paths in `after`, renumbered to the same records' places in `before` when
/// `after` reorders sections or adds or removes top-level records. Records new in `after` are dropped:
/// only line edits add records, and their whole object run is allowed instead.
///
/// shortcut: a session that both reorders sections and adds or removes lines is mapped by record
/// alignment alone, which sees the reorder as removals and additions, so its save is refused; map
/// the two in turn if that combination is needed.
pub fn paths_in_before(before: &ReportPart, after: &ReportPart, edited: Vec<EditedRecord>) -> Vec<EditedRecord> {
    let (Some(old), Some(new)) = (before.rpt.stream(&StreamId::Contents), after.rpt.stream(&StreamId::Contents)) else {
        return edited;
    };
    let (old_roots, new_roots) = (old.record_tree(), new.record_tree());
    let mut old_index_of = vec![None; new_roots.len()];
    match section_order(&old_roots, old.logical_bytes(), &new_roots, new.logical_bytes()) {
        Some(order) => order.iter().enumerate().for_each(|(old_index, &new_index)| old_index_of[new_index] = Some(old_index)),
        None if old_roots.len() == new_roots.len() => return edited,
        None => {
            for pair in align(&old_roots, old.logical_bytes(), &new_roots, new.logical_bytes()) {
                if let Aligned::Both(old_index, new_index) = pair {
                    old_index_of[new_index] = Some(old_index);
                }
            }
        }
    }
    edited
        .into_iter()
        .filter_map(|mut record| {
            let top = record.path.first_mut()?;
            top.0 = old_index_of.get(top.0).copied().flatten()?;
            Some(record)
        })
        .collect()
}

struct TreeDiff<'a> {
    report: String,
    stream_path: String,
    before: &'a [u8],
    after: &'a [u8],
    changes: Vec<RecordChange>,
}

impl TreeDiff<'_> {
    fn children(&mut self, before: &[RecordNode], after: &[RecordNode], parent: &[RecordStep]) {
        for pair in align(before, self.before, after, self.after) {
            match pair {
                Aligned::Both(old, new) => self.node(&before[old], &after[new], step_path(parent, old, before[old].rtype)),
                Aligned::OnlyBefore(old) => {
                    self.push(step_path(parent, old, before[old].rtype), RecordChangeKind::Removed, Vec::new())
                }
                Aligned::OnlyAfter(new) => {
                    self.push(step_path(parent, new, after[new].rtype), RecordChangeKind::Added, Vec::new())
                }
            }
        }
    }

    fn node(&mut self, old: &RecordNode, new: &RecordNode, path: Vec<RecordStep>) {
        let runs_equal = old.runs(self.before).eq(new.runs(self.after)) && old.schema == new.schema;
        let old_header = &self.before[old.offset..old.content_start];
        let new_header = &self.after[new.offset..new.content_start];
        let old_length = old.content_end - old.content_start;
        let new_length = new.content_end - new.content_start;
        let kind = if !runs_equal || (old_header != new_header && old_length == new_length) {
            Some(RecordChangeKind::ContentChanged)
        } else if old_header != new_header {
            Some(RecordChangeKind::LengthOnly)
        } else {
            None
        };
        if let Some(kind) = kind {
            let fields = if kind == RecordChangeKind::ContentChanged {
                field_differences(old, self.before, new, self.after)
            } else {
                Vec::new()
            };
            self.push(path.clone(), kind, fields);
        }
        self.children(&old.children, &new.children, &path);
    }

    fn push(&mut self, path: Vec<RecordStep>, kind: RecordChangeKind, fields: Vec<FieldDifference>) {
        self.changes.push(RecordChange {
            report: self.report.clone(),
            stream_path: self.stream_path.clone(),
            path,
            kind,
            fields,
        });
    }
}

fn step_path(parent: &[RecordStep], index: usize, rtype: u16) -> Vec<RecordStep> {
    let mut path = parent.to_vec();
    path.push(RecordStep { index, rtype });
    path
}

fn field_differences(old: &RecordNode, before: &[u8], new: &RecordNode, after: &[u8]) -> Vec<FieldDifference> {
    let (Some(old_fields), Some(new_fields)) =
        (fields::read(old, before, Dialect::Contents), fields::read(new, after, Dialect::Contents))
    else {
        return Vec::new();
    };
    old_fields
        .fields
        .iter()
        .filter_map(|old_field| {
            let new_field = new_fields.fields.iter().find(|field| field.path == old_field.path)?;
            (new_field.value != old_field.value).then(|| FieldDifference {
                name: old_field.path.clone(),
                before: old_field.value.clone(),
                after: new_field.value.clone(),
            })
        })
        .collect()
}

enum Aligned {
    Both(usize, usize),
    OnlyBefore(usize),
    OnlyAfter(usize),
}

/// Pairs sibling records: byte-identical records first, then records of the same type in the gaps
/// between them, so an inserted or removed run lines up with its true neighbours.
fn align(before: &[RecordNode], before_bytes: &[u8], after: &[RecordNode], after_bytes: &[u8]) -> Vec<Aligned> {
    let old_records: Vec<&[u8]> = before.iter().map(|node| &before_bytes[node.offset..node.content_end]).collect();
    let new_records: Vec<&[u8]> = after.iter().map(|node| &after_bytes[node.offset..node.content_end]).collect();
    let old_types: Vec<u16> = before.iter().map(|node| node.rtype).collect();
    let new_types: Vec<u16> = after.iter().map(|node| node.rtype).collect();
    let prefix = old_records.iter().zip(&new_records).take_while(|(old, new)| old == new).count();
    let suffix = old_records[prefix..]
        .iter()
        .rev()
        .zip(new_records[prefix..].iter().rev())
        .take_while(|(old, new)| old == new)
        .count();
    let (old_end, new_end) = (before.len() - suffix, after.len() - suffix);

    let mut pairs: Vec<Aligned> = (0..prefix).map(|index| Aligned::Both(index, index)).collect();
    if old_types[prefix..old_end] == new_types[prefix..new_end] {
        // Only edits in place: pair by position.
        pairs.extend((prefix..old_end).map(|index| Aligned::Both(index, index)));
    } else {
        // shortcut: quadratic in the span between the first and last change, fine for one splice
        // and its counts; switch to a linear diff if multi-splice edits need it.
        let anchors = longest_common_subsequence(&old_records[prefix..old_end], &new_records[prefix..new_end]);
        let (mut old_gap, mut new_gap) = (prefix, prefix);
        let anchors = anchors.into_iter().filter_map(|pair| match pair {
            Aligned::Both(old, new) => Some((old + prefix, new + prefix)),
            _ => None,
        });
        for (old, new) in anchors.chain(std::iter::once((old_end, new_end))) {
            pairs.extend(align_by_type(&old_types[old_gap..old], &new_types[new_gap..new], old_gap, new_gap));
            if old < old_end {
                pairs.push(Aligned::Both(old, new));
            }
            (old_gap, new_gap) = (old + 1, new + 1);
        }
    }
    pairs.extend((0..suffix).map(|offset| Aligned::Both(old_end + offset, new_end + offset)));
    pairs
}

/// Pairs records by type alone: a shared prefix and suffix first, then a longest common
/// subsequence. Indexes are offset by where the slices start.
fn align_by_type(old: &[u16], new: &[u16], old_offset: usize, new_offset: usize) -> Vec<Aligned> {
    let prefix = old.iter().zip(new).take_while(|(old, new)| old == new).count();
    let suffix = old[prefix..].iter().rev().zip(new[prefix..].iter().rev()).take_while(|(old, new)| old == new).count();
    let mut pairs: Vec<Aligned> = (0..prefix).map(|index| Aligned::Both(index, index)).collect();
    pairs.extend(longest_common_subsequence(&old[prefix..old.len() - suffix], &new[prefix..new.len() - suffix]).into_iter().map(
        |pair| match pair {
            Aligned::Both(o, n) => Aligned::Both(o + prefix, n + prefix),
            Aligned::OnlyBefore(o) => Aligned::OnlyBefore(o + prefix),
            Aligned::OnlyAfter(n) => Aligned::OnlyAfter(n + prefix),
        },
    ));
    let (old_tail, new_tail) = (old.len() - suffix, new.len() - suffix);
    pairs.extend((0..suffix).map(|offset| Aligned::Both(old_tail + offset, new_tail + offset)));
    pairs
        .into_iter()
        .map(|pair| match pair {
            Aligned::Both(o, n) => Aligned::Both(o + old_offset, n + new_offset),
            Aligned::OnlyBefore(o) => Aligned::OnlyBefore(o + old_offset),
            Aligned::OnlyAfter(n) => Aligned::OnlyAfter(n + new_offset),
        })
        .collect()
}

fn longest_common_subsequence<T: PartialEq>(old: &[T], new: &[T]) -> Vec<Aligned> {
    let mut table = vec![vec![0u32; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            table[i][j] = if old[i] == new[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut pairs = Vec::new();
    while i < old.len() && j < new.len() {
        if old[i] == new[j] {
            pairs.push(Aligned::Both(i, j));
            i += 1;
            j += 1;
        } else if table[i + 1][j] >= table[i][j + 1] {
            pairs.push(Aligned::OnlyBefore(i));
            i += 1;
        } else {
            pairs.push(Aligned::OnlyAfter(j));
            j += 1;
        }
    }
    pairs.extend((i..old.len()).map(Aligned::OnlyBefore));
    pairs.extend((j..new.len()).map(Aligned::OnlyAfter));
    pairs
}
pub fn path_label(change: &RecordChange) -> String {
    let steps: Vec<String> = change
        .path
        .iter()
        .map(|step| {
            let name = fields::table_name(step.rtype, Dialect::Contents).unwrap_or("record");
            format!("[{}] {:#06x} {name}", step.index, step.rtype)
        })
        .collect();
    format!("{} › {}", change.report, steps.join(" › "))
}

fn summarize(comparison: &Comparison) -> String {
    let streams: Vec<String> = comparison
        .changed_streams()
        .map(|stream| format!("{} ({:?})", display_path(&stream.path), stream.kind))
        .collect();
    let records: Vec<String> = comparison
        .records
        .iter()
        .map(|record| format!("{} ({:?})", path_label(record), record.kind))
        .collect();
    format!("streams [{}], records [{}]", streams.join(", "), records.join(", "))
}

/// The text `rpt verify` prints. Text field values appear only when `show_text` is set.
pub fn render(comparison: &Comparison, show_text: bool) -> String {
    let mut out = String::new();
    for stream in &comparison.streams {
        let label = match stream.kind {
            StreamChangeKind::Added => "added",
            StreamChangeKind::Removed => "removed",
            StreamChangeKind::Changed => "changed",
            StreamChangeKind::ReencodedIdentical => "re-encoded, records identical",
        };
        let _ = writeln!(out, "stream {}: {label}", display_path(&stream.path));
    }
    for record in &comparison.records {
        let kind = match record.kind {
            RecordChangeKind::Added => "added",
            RecordChangeKind::Removed => "removed",
            RecordChangeKind::ContentChanged => "content changed",
            RecordChangeKind::LengthOnly => "length only",
            RecordChangeKind::Moved => "moved",
        };
        let _ = writeln!(out, "record {} [{}]: {kind}", path_label(record), record.stream_path);
        for field in &record.fields {
            let _ = writeln!(
                out,
                "  {}: {} -> {}",
                field.name,
                field_value_label(&field.before, show_text),
                field_value_label(&field.after, show_text)
            );
        }
    }
    if comparison.records.is_empty() {
        let _ = writeln!(out, "no record changes");
    }
    out
}

fn field_value_label(value: &FieldValue, show_text: bool) -> String {
    match value {
        FieldValue::Uint(number) => number.to_string(),
        FieldValue::Int(number) => number.to_string(),
        FieldValue::Float(number) => number.to_string(),
        FieldValue::Text(text) if show_text => format!("{text:?}"),
        FieldValue::Text(text) => format!("<text, {} chars>", text.chars().count()),
        _ if show_text => format!("{value:?}"),
        _ => "<value>".to_string(),
    }
}
