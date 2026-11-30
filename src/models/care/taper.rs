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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn taper_lookup_uses_inclusive_dates_and_the_first_valid_match() {
        let first = json!({"start_date": "2026-06-01", "end_date": "2026-06-03"});
        let overlapping = json!({"start_date": "2026-06-02", "end_date": "2026-06-04"});
        let following = json!({"start_date": "2026-06-06", "end_date": "2026-06-06"});
        let config = json!({"taper_steps": [
            {"start_date": "bad", "end_date": "2026-06-30"},
            {"start_date": "2026-06-01", "end_date": 30},
            {"start_date": "2026-06-01"},
            first.clone(),
            overlapping.clone(),
            following.clone(),
        ]});

        for (day, expected) in [
            (1, Some(&first)),
            (2, Some(&first)),
            (3, Some(&first)),
            (4, Some(&overlapping)),
            (5, None),
            (6, Some(&following)),
        ] {
            let day = NaiveDate::from_ymd_opt(2026, 6, day).unwrap();
            assert_eq!(covering_step(&config, day, parse_date), expected, "{day}");
        }

        let day = NaiveDate::from_ymd_opt(2026, 6, 1).unwrap();
        assert_eq!(covering_step(&json!({}), day, parse_date), None);
        assert_eq!(
            covering_step(&json!({"taper_steps": {}}), day, parse_date),
            None
        );

        let unpadded = json!({"start_date": "2026-6-1", "end_date": "2026-6-3"});
        let config = json!({"taper_steps": [unpadded.clone()]});
        assert_eq!(covering_step(&config, day, parse_date), Some(&unpadded));
    }
}
