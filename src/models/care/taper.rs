use chrono::NaiveDate;
use serde_json::Value;

pub(super) fn covering_step(
    config: &Value,
    day: NaiveDate,
    parse: fn(&str) -> Option<NaiveDate>,
) -> Option<&Value> {
    config.get("taper_steps")?.as_array()?.iter().find(|step| {
        let start = step
            .get("start_date")
            .and_then(Value::as_str)
            .and_then(parse);
        let end = step.get("end_date").and_then(Value::as_str).and_then(parse);
        start
            .zip(end)
            .is_some_and(|(start, end)| (start..=end).contains(&day))
    })
}

pub(super) fn parse_date(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
}
