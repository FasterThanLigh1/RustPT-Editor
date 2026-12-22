//! The parameter prompt: what to ask for, and turning typed text into parameter values.

use std::collections::BTreeMap;

use rpt_data::{Parameters, normalize_param_name};
use rpt_formula::eval::{Date, Time, Value};
use rpt_model::{FieldKindData, ParameterField, Report};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParameterPrompt {
    pub name: String,
    pub prompt: String,
    /// String, Number, Currency, Boolean, Date, Time or DateTime.
    pub value_type: String,
    pub defaults: Vec<String>,
    pub multiple: bool,
    pub range: bool,
    pub allow_null: bool,
}

/// The parameters a user is asked for; subreport link parameters (`Pm-...`) are filled by the
/// main report and are not prompted.
pub fn prompts(report: &Report) -> Vec<ParameterPrompt> {
    report
        .data_definition
        .field_definitions
        .iter()
        .filter_map(|definition| match &definition.kind {
            FieldKindData::Parameter(parameter) if !definition.name.starts_with("Pm-") => {
                Some(prompt(&definition.name, parameter))
            }
            _ => None,
        })
        .collect()
}

fn prompt(name: &str, parameter: &ParameterField) -> ParameterPrompt {
    let value_kind = format!("{:?}", parameter.value_kind);
    ParameterPrompt {
        name: name.to_string(),
        prompt: parameter.prompt_text.clone().filter(|text| !text.trim().is_empty()).unwrap_or_else(|| name.to_string()),
        value_type: value_kind.trim_end_matches("Parameter").to_string(),
        defaults: parameter.default_values.iter().map(|value| value.value.clone()).collect(),
        multiple: parameter.allow_multiple_values,
        range: parameter.default_values.iter().chain(&parameter.current_values).any(|value| value.range.is_some()),
        allow_null: parameter.allow_null_value,
    }
}

/// Parses entered text into render parameters. A range parameter gets `[from, to]`; a
/// multi-value parameter gets one entry per value; any other gets one entry.
pub fn parse_values(prompts: &[ParameterPrompt], entered: &BTreeMap<String, Vec<String>>) -> Result<Parameters, String> {
    let mut parameters = Parameters::new();
    for prompt in prompts {
        let texts = entered.get(&prompt.name).cloned().unwrap_or_default();
        let value = if prompt.range {
            parse_range(prompt, &texts)?
        } else if prompt.multiple {
            let values: Result<Vec<Value>, String> = texts
                .iter()
                .filter(|text| !text.trim().is_empty())
                .map(|text| parse_one(prompt, text))
                .collect();
            Value::Array(values?)
        } else {
            parse_one(prompt, texts.first().map(String::as_str).unwrap_or(""))?
        };
        parameters.insert(normalize_param_name(&prompt.name), value);
    }
    Ok(parameters)
}

fn parse_range(prompt: &ParameterPrompt, texts: &[String]) -> Result<Value, String> {
    let bound = |index: usize| -> Result<Value, String> {
        match texts.get(index).map(|text| text.trim()).filter(|text| !text.is_empty()) {
            Some(text) => parse_typed(&prompt.value_type, text).ok_or_else(|| invalid(prompt, text)),
            None => Ok(Value::Null),
        }
    };
    Ok(Value::Range { lo: Box::new(bound(0)?), hi: Box::new(bound(1)?), lo_incl: true, hi_incl: true })
}

fn parse_one(prompt: &ParameterPrompt, text: &str) -> Result<Value, String> {
    let text = text.trim();
    if text.is_empty() {
        return if prompt.allow_null || prompt.value_type == "String" {
            Ok(if prompt.value_type == "String" { Value::Str(String::new()) } else { Value::Null })
        } else {
            Err(format!("{} needs a value.", prompt.prompt))
        };
    }
    parse_typed(&prompt.value_type, text).ok_or_else(|| invalid(prompt, text))
}

fn invalid(prompt: &ParameterPrompt, text: &str) -> String {
    format!("{}: \"{text}\" is not a valid {}.", prompt.prompt, prompt.value_type.to_lowercase())
}

pub fn parse_typed(value_type: &str, text: &str) -> Option<Value> {
    match value_type {
        "Number" => text.parse().ok().map(Value::Number),
        "Currency" => text.parse().ok().map(Value::Currency),
        "Boolean" => match text.to_lowercase().as_str() {
            "true" | "yes" => Some(Value::Bool(true)),
            "false" | "no" => Some(Value::Bool(false)),
            _ => None,
        },
        "Date" => parse_date(text).map(Value::Date),
        "Time" => parse_time(text).map(Value::Time),
        "DateTime" => {
            let (date, time) = text.split_once([' ', 'T']).unwrap_or((text, "00:00"));
            Some(Value::DateTime(parse_date(date)?, parse_time(time)?))
        }
        _ => Some(Value::Str(text.to_string())),
    }
}

/// `YYYY-MM-DD`.
fn parse_date(text: &str) -> Option<Date> {
    let mut parts = text.trim().splitn(3, '-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u8 = parts.next()?.parse().ok()?;
    let day: u8 = parts.next()?.parse().ok()?;
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => return None,
    };
    (1..=days_in_month).contains(&day).then(|| Date::new(year, month, day))
}

/// `HH:MM` or `HH:MM:SS`.
fn parse_time(text: &str) -> Option<Time> {
    let mut parts = text.trim().split(':');
    let hour: u8 = parts.next()?.parse().ok()?;
    let minute: u8 = parts.next()?.parse().ok()?;
    let second: u8 = parts.next().map(|s| s.parse().ok()).unwrap_or(Some(0))?;
    (hour < 24 && minute < 60 && second < 60 && parts.next().is_none()).then(|| Time::new(hour, minute, second))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prompt_of(value_type: &str) -> ParameterPrompt {
        ParameterPrompt {
            name: "P".into(),
            prompt: "P".into(),
            value_type: value_type.into(),
            defaults: vec![],
            multiple: false,
            range: false,
            allow_null: false,
        }
    }

    fn parse(prompt: ParameterPrompt, values: &[&str]) -> Result<Value, String> {
        let entered = BTreeMap::from([("P".to_string(), values.iter().map(|v| v.to_string()).collect())]);
        parse_values(&[prompt], &entered).map(|mut parameters| parameters.remove("p").unwrap())
    }

    #[test]
    fn each_type_parses() {
        assert_eq!(parse(prompt_of("Number"), &["12.5"]), Ok(Value::Number(12.5)));
        assert_eq!(parse(prompt_of("Currency"), &["3"]), Ok(Value::Currency(3.0)));
        assert_eq!(parse(prompt_of("Boolean"), &["true"]), Ok(Value::Bool(true)));
        assert_eq!(parse(prompt_of("Date"), &["2026-01-01"]), Ok(Value::Date(Date::new(2026, 1, 1))));
        assert_eq!(parse(prompt_of("Time"), &["09:30"]), Ok(Value::Time(Time::new(9, 30, 0))));
        assert_eq!(
            parse(prompt_of("DateTime"), &["2026-01-01 09:30:15"]),
            Ok(Value::DateTime(Date::new(2026, 1, 1), Time::new(9, 30, 15)))
        );
        assert_eq!(parse(prompt_of("String"), &["Hà Nội"]), Ok(Value::Str("Hà Nội".into())));
    }

    #[test]
    fn invalid_values_are_refused() {
        assert!(parse(prompt_of("Number"), &["abc"]).unwrap_err().contains("\"abc\" is not a valid number"));
        assert!(parse(prompt_of("Date"), &["2026-02-30"]).is_err());
        assert!(parse(prompt_of("Number"), &[""]).unwrap_err().contains("needs a value"));
    }

    #[test]
    fn multiple_and_range() {
        let mut multiple = prompt_of("Number");
        multiple.multiple = true;
        assert_eq!(parse(multiple, &["1", "2"]), Ok(Value::Array(vec![Value::Number(1.0), Value::Number(2.0)])));
        let mut range = prompt_of("Number");
        range.range = true;
        let Value::Range { lo, hi, .. } = parse(range, &["1", ""]).unwrap() else { panic!() };
        assert_eq!((*lo, *hi), (Value::Number(1.0), Value::Null));
    }
}
