//! Feeds DataSet XML tables to the renderer: the tables go into in-memory SQLite and rpt-rs's own
//! query builder joins them by the report's table links.

use std::collections::BTreeMap;

use base64::Engine;
use rpt_data::{Cell, EmptySource, RowSource, ScopeData, cell_to_value};
use rpt_formula::eval::Value;
use rpt_db_sqlite::SqliteSource;
use rpt_model::{FieldValueType, Report};
use rpt_query::{Dialect, QueryColumn, SqlQuery, build_query_for_report};
use rusqlite::Connection;

use crate::dataset_xml::{DataSet, DataTable};

pub struct XmlData {
    connection: Connection,
    /// Problems that do not stop the preview, e.g. a table missing from the XML.
    pub notes: Vec<String>,
}

/// One SQLite table: the report's table name and the union of the columns every part declares.
struct TablePlan {
    name: String,
    columns: Vec<(String, FieldValueType)>,
}

impl XmlData {
    /// Loads the XML tables the main report and its subreports use, and checks every value they
    /// fetch against the type the report declares. `has_file` is false when no XML was chosen.
    pub fn load(data_set: &DataSet, report: &Report, has_file: bool) -> Result<XmlData, String> {
        let connection = Connection::open_in_memory().map_err(|error| error.to_string())?;
        let mut notes = Vec::new();
        let parts = report_parts(report);
        for plan in table_plans(&parts) {
            match data_set.table(&plan.name) {
                Some(table) => {
                    check_types(&plan, table)?;
                    create_table(&connection, &plan, Some(table))?;
                }
                None => {
                    if has_file {
                        notes.push(format!("Table {} is not in the XML file, so it has no rows.", plan.name));
                    }
                    create_table(&connection, &plan, None)?;
                }
            }
        }
        Ok(XmlData { connection, notes })
    }

    /// The joined rows for one report part.
    pub fn rows(&self, report: &Report) -> Result<Box<dyn RowSource>, String> {
        let Some(query) = query_for(report) else {
            return Ok(Box::new(EmptySource));
        };
        SqliteSource::run_query(&self.connection, &query)
            .map(|source| Box::new(source) as Box<dyn RowSource>)
            .map_err(|error| error.to_string())
    }
}

impl ScopeData for XmlData {
    fn rows_for(&self, report: &Report) -> Option<Box<dyn RowSource>> {
        self.rows(report).ok()
    }
}

fn report_parts(report: &Report) -> Vec<&Report> {
    let mut parts = vec![report];
    parts.extend(report.subreports.iter().map(|subreport| subreport.report.as_ref()));
    parts
}

/// A copy of the report whose SQL commands are plain tables: Crystal Reports binds an ADO.NET
/// DataSet table in place of a command.
fn bindable(report: &Report) -> Report {
    let mut copy = report.clone();
    for table in &mut copy.database.tables {
        table.command_text = None;
    }
    copy
}

fn query_for(report: &Report) -> Option<SqlQuery> {
    build_query_for_report(&bindable(report), &[], None, &[], Dialect::Sqlite).ok()
}

fn table_plans(parts: &[&Report]) -> Vec<TablePlan> {
    let mut plans: BTreeMap<String, TablePlan> = BTreeMap::new();
    for part in parts {
        for table in &part.database.tables {
            let plan = plans
                .entry(table.name.to_lowercase())
                .or_insert_with(|| TablePlan { name: table.name.clone(), columns: Vec::new() });
            for field in &table.data_fields {
                if !plan.columns.iter().any(|(name, _)| name.eq_ignore_ascii_case(&field.name)) {
                    plan.columns.push((field.name.clone(), field.value_type));
                }
            }
        }
        add_query_columns(part, &mut plans);
    }
    plans.into_values().collect()
}

/// Columns the query selects but the table does not declare still need to exist in SQLite.
fn add_query_columns(part: &Report, plans: &mut BTreeMap<String, TablePlan>) {
    let Some(query) = query_for(part) else { return };
    for column in query.columns.iter().filter(|column| column.expr.is_none()) {
        let Some(table_name) = table_name_for_alias(part, column) else { continue };
        if let Some(plan) = plans.get_mut(&table_name.to_lowercase())
            && !plan.columns.iter().any(|(name, _)| name.eq_ignore_ascii_case(&column.field))
        {
            plan.columns.push((column.field.clone(), column.value_type));
        }
    }
}

fn table_name_for_alias(part: &Report, column: &QueryColumn) -> Option<String> {
    part.database
        .tables
        .iter()
        .find(|table| table.alias.eq_ignore_ascii_case(&column.alias))
        .map(|table| table.name.clone())
}

fn create_table(connection: &Connection, plan: &TablePlan, data: Option<&DataTable>) -> Result<(), String> {
    let column_list: Vec<String> = plan
        .columns
        .iter()
        .map(|(name, value_type)| {
            let sql_type = if value_type.is_binary() { "BLOB" } else { "TEXT" };
            format!("{} {sql_type}", quote(name))
        })
        .collect();
    let create = format!("CREATE TABLE IF NOT EXISTS {} ({})", quote(&plan.name), column_list.join(", "));
    connection.execute(&create, []).map_err(|error| error.to_string())?;
    let Some(data) = data else { return Ok(()) };
    if plan.columns.is_empty() {
        return Ok(());
    }

    let placeholders = vec!["?"; plan.columns.len()].join(", ");
    let names: Vec<String> = plan.columns.iter().map(|(name, _)| quote(name)).collect();
    let insert = format!("INSERT INTO {} ({}) VALUES ({placeholders})", quote(&plan.name), names.join(", "));
    let mut statement = connection.prepare(&insert).map_err(|error| error.to_string())?;
    let source_indexes: Vec<Option<usize>> = plan
        .columns
        .iter()
        .map(|(name, _)| data.columns.iter().position(|column| column.eq_ignore_ascii_case(name)))
        .collect();
    for row in &data.rows {
        let values: Vec<rusqlite::types::Value> = plan
            .columns
            .iter()
            .zip(&source_indexes)
            .map(|((_, value_type), index)| sql_value(*value_type, index.and_then(|i| row[i].as_deref())))
            .collect();
        statement.execute(rusqlite::params_from_iter(values)).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn sql_value(value_type: FieldValueType, text: Option<&str>) -> rusqlite::types::Value {
    use rusqlite::types::Value;
    match text {
        None => Value::Null,
        Some(text) if value_type.is_binary() => base64::engine::general_purpose::STANDARD
            .decode(text.trim())
            .map(Value::Blob)
            .unwrap_or(Value::Null),
        Some(text) if text.is_empty() && !is_text_type(value_type) => Value::Null,
        Some(text) => Value::Text(normalized(value_type, text).to_string()),
    }
}

/// .NET writes a date column as a full timestamp (`2026-01-03T00:00:00+07:00`); keep the date.
fn normalized(value_type: FieldValueType, text: &str) -> &str {
    match value_type {
        FieldValueType::Date => text.split('T').next().unwrap_or(text),
        _ => text,
    }
}

fn is_text_type(value_type: FieldValueType) -> bool {
    matches!(value_type, FieldValueType::String | FieldValueType::PersistentMemo | FieldValueType::Unknown)
}

/// Stops at the first value the report's declared type cannot read, naming where it is.
fn check_types(plan: &TablePlan, table: &DataTable) -> Result<(), String> {
    for (name, value_type) in &plan.columns {
        if value_type.is_binary() || is_text_type(*value_type) {
            continue;
        }
        let Some(index) = table.columns.iter().position(|column| column.eq_ignore_ascii_case(name)) else {
            continue;
        };
        for (row_number, row) in table.rows.iter().enumerate() {
            let Some(text) = row[index].as_deref().filter(|text| !text.is_empty()) else { continue };
            let cell = Cell::Text(normalized(*value_type, text).to_string());
            // rpt-data turns an unreadable value into null (numbers) or keeps it as text (dates).
            if matches!(cell_to_value(*value_type, Some(&cell)), Value::Null | Value::Str(_)) {
                return Err(format!(
                    "Table {}, row {}, column {}: \"{text}\" is not a valid {value_type:?}.",
                    table.name,
                    row_number + 1,
                    name
                ));
            }
        }
    }
    Ok(())
}

fn quote(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dataset_xml::parse;
    use crate::test_support::{FIXTURES, fixture_report, synthetic_path};

    fn synthetic(name: &str) -> DataSet {
        parse(&std::fs::read_to_string(synthetic_path(name)).unwrap()).unwrap()
    }

    #[test]
    fn query_runs_for_every_fixture_and_part() {
        for name in FIXTURES {
            let report = fixture_report(name);
            let stem = name.trim_end_matches(".rpt");
            let data = XmlData::load(&synthetic(&format!("{stem}.xml")), &report, true).unwrap();
            for part in report_parts(&report) {
                let rows = data.rows(part).unwrap_or_else(|error| panic!("{name}: {error}"));
                if query_for(part).is_some() {
                    assert!(!rows.rows().is_empty(), "{name}: no rows");
                }
            }
        }
    }

    #[test]
    fn subreport_gets_rows_through_scope() {
        let report = fixture_report("Top5USAsubCanada.rpt");
        let data = XmlData::load(&synthetic("Top5USAsubCanada.xml"), &report, true).unwrap();
        let subreport = &report.subreports[0].report;
        assert!(!data.rows_for(subreport).unwrap().rows().is_empty());
    }

    #[test]
    fn bad_number_names_table_row_and_column() {
        let report = fixture_report("Top5USAsubCanada.rpt");
        let error = XmlData::load(&synthetic("bad-number.xml"), &report, true).err().unwrap();
        assert!(error.starts_with("Table Orders, row 2, column Order Amount:"), "{error}");
    }

    #[test]
    fn missing_table_is_noted_and_empty() {
        let report = fixture_report("Top5USAsubCanada.rpt");
        let data = XmlData::load(&DataSet::default(), &report, true).unwrap();
        assert!(data.notes.iter().any(|note| note.contains("Orders")));
        assert!(data.rows(&report).unwrap().rows().is_empty());
        assert!(XmlData::load(&DataSet::default(), &report, false).unwrap().notes.is_empty());
    }
}

