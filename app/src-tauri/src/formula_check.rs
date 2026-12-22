//! Syntax and reference check for a formula being edited.

use rpt_formula::{Severity, Syntax, ValidationContext, validate_str};
use rpt_model::{FieldKindData, Report};
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormulaProblem {
    pub is_error: bool,
    pub message: String,
    pub line: usize,
    pub column: usize,
}

/// Checks `text` in the syntax of the formula `name` against the part's known names. Unknown
/// function names stay warnings (no custom-function set is given), so a function the checker does
/// not know never blocks a formula on its own.
pub fn check(report: &Report, name: &str, text: &str) -> Vec<FormulaProblem> {
    validate_str(text, syntax_of(report, name), &context(report))
        .into_iter()
        .map(|diagnostic| {
            let (line, column) = line_and_column(text, diagnostic.start);
            FormulaProblem {
                is_error: matches!(diagnostic.severity, Severity::Error),
                message: diagnostic.message,
                line,
                column,
            }
        })
        .collect()
}

fn syntax_of(report: &Report, name: &str) -> Syntax {
    let basic = report.data_definition.field_definitions.iter().any(|definition| {
        definition.name.eq_ignore_ascii_case(name.trim_start_matches('@'))
            && matches!(&definition.kind, FieldKindData::Formula(formula) if format!("{:?}", formula.syntax) == "Basic")
    });
    if basic { Syntax::Basic } else { Syntax::Crystal }
}

fn context(report: &Report) -> ValidationContext {
    let mut fields = Vec::new();
    for table in &report.database.tables {
        fields.extend(table.data_fields.iter().map(|field| format!("{}.{}", table.alias, field.name)));
    }
    let (mut formulas, mut parameters, mut running_totals, mut sql_expressions) = (vec![], vec![], vec![], vec![]);
    for definition in &report.data_definition.field_definitions {
        let name = definition.name.clone();
        match &definition.kind {
            FieldKindData::Formula(_) => formulas.push(name),
            FieldKindData::Parameter(_) => parameters.push(name),
            FieldKindData::RunningTotal(_) => running_totals.push(name),
            FieldKindData::SqlExpression(_) => sql_expressions.push(name),
            _ => {}
        }
    }
    ValidationContext::new()
        .with_fields(fields)
        .with_formulas(formulas)
        .with_parameters(parameters)
        .with_running_totals(running_totals)
        .with_sql_expressions(sql_expressions)
}

/// 1-based line and column (in characters) of a byte offset.
fn line_and_column(text: &str, byte_offset: usize) -> (usize, usize) {
    let before = &text[..text.floor_char_boundary(byte_offset.min(text.len()))];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    (line, column)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::fixture_report;

    #[test]
    fn clean_formula_has_no_errors() {
        let report = fixture_report("02_product_catalog.rpt");
        assert!(check(&report, "Price", "{product.unit_price} * 2").iter().all(|problem| !problem.is_error));
    }

    #[test]
    fn syntax_error_has_a_position() {
        let report = fixture_report("02_product_catalog.rpt");
        let problems = check(&report, "Price", "{product.unit_price} *\n(");
        let error = problems.iter().find(|problem| problem.is_error).expect("an error");
        assert!(error.line >= 1 && error.column >= 1);
    }

    #[test]
    fn unknown_field_is_an_error() {
        let report = fixture_report("02_product_catalog.rpt");
        let problems = check(&report, "Price", "{product.unit_prise} * 2");
        assert!(problems.iter().any(|problem| problem.is_error && problem.message.to_lowercase().contains("unit_prise")), "{problems:?}");
    }

    #[test]
    fn line_and_column_count_characters() {
        assert_eq!(line_and_column("ab\nTổng x", 3 + "Tổng ".len()), (2, 6));
    }
}
