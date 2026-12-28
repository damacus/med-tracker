use super::*;
use crate::models::care::dose_occurrences::SourceKey;
use crate::models::care::taper::{covering_step, parse_date};
use loco_rs::model::TenantQueryExt;
use std::collections::{BTreeMap, HashMap, HashSet};

pub(super) fn applies_on(source: &Source, date: NaiveDate) -> bool {
    let Some(kind) = source.schedule_type else {
        return true;
    };
    let (Some(start), Some(end)) = (
        source.start_date,
        super::super::treatments::effective_end(kind, source.end_date),
    ) else {
        return false;
    };
    if date < start || date > end {
        return false;
    }
    let config = source.schedule_config.as_ref();
    match kind {
        2 => config
            .and_then(|v| v.get("weekdays"))
            .and_then(Value::as_array)
            .is_some_and(|days| {
                days.iter()
                    .any(|day| crate::models::care::dose_occurrences::weekday_matches(day, date))
            }),
        3 => config
            .and_then(|v| v.get("dates"))
            .and_then(Value::as_array)
            .is_some_and(|dates| {
                dates
                    .iter()
                    .any(|value| value.as_str() == Some(&date.to_string()))
            }),
        5 => config
            .and_then(|config| covering_step(config, date, parse_date))
            .is_some(),
        6 => (date - start).num_days() % 2 == 0,
        _ => true,
    }
}

fn local_midnight_utc(date: NaiveDate, zone: chrono_tz::Tz) -> Result<NaiveDateTime, ApiError> {
    let midnight = date.and_hms_opt(0, 0, 0).expect("midnight is valid");
    zone.from_local_datetime(&midnight)
        .earliest()
        .or_else(|| chrono_tz::GapInfo::new(&midnight, &zone).and_then(|gap| gap.end))
        .map(|time| time.with_timezone(&Utc).naive_utc())
        .ok_or_else(|| error(ErrorKind::Validation, "taken_at is invalid"))
}

fn cycle_bounds(
    time: NaiveDateTime,
    cycle: Option<i32>,
    zone: chrono_tz::Tz,
) -> Result<(NaiveDateTime, NaiveDateTime), ApiError> {
    cycle_bounds_in_zone(time, cycle, zone)
}

pub(super) fn cycle_bounds_in_zone(
    time: NaiveDateTime,
    cycle: Option<i32>,
    zone: chrono_tz::Tz,
) -> Result<(NaiveDateTime, NaiveDateTime), ApiError> {
    let date = local_date_in_zone(time, zone);
    let start = match cycle.unwrap_or(0) {
        1 => date - Duration::days(date.weekday().num_days_from_monday() as i64),
        2 => NaiveDate::from_ymd_opt(date.year(), date.month(), 1).unwrap_or(date),
        _ => date,
    };
    let end = match cycle.unwrap_or(0) {
        1 => start + Duration::weeks(1),
        2 => {
            let (year, month) = if start.month() == 12 {
                (start.year() + 1, 1)
            } else {
                (start.year(), start.month() + 1)
            };
            NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(start + Duration::days(31))
        }
        _ => start + Duration::days(1),
    };
    Ok((
        local_midnight_utc(start, zone)?,
        local_midnight_utc(end, zone)?,
    ))
}

fn timing_sources(
    sources: impl Iterator<Item = Source>,
    taken_at: NaiveDateTime,
    zone: chrono_tz::Tz,
) -> (Vec<Source>, Vec<Source>) {
    sources.partition(|source| {
        applies_on(
            source,
            local_date_in_zone(taken_at, source.zone.unwrap_or(zone)),
        )
    })
}

fn time_range(start: NaiveDateTime, end: NaiveDateTime) -> Condition {
    let time = medication_take::Column::TakenAt;
    Condition::all()
        .add_option((start != NaiveDateTime::MIN).then(|| time.gte(start)))
        .add_option((end != NaiveDateTime::MAX).then(|| time.lte(end)))
}

type HistoryWindow = (NaiveDateTime, NaiveDateTime);

struct HistoryWindows {
    applicable: Option<HistoryWindow>,
    cooldown: Option<HistoryWindow>,
}

fn history_windows(
    applicable: &[Source],
    taken_at: NaiveDateTime,
    zone: chrono_tz::Tz,
    purpose: TimingPurpose,
) -> Result<HistoryWindows, ApiError> {
    let mut has_cycle_limit = false;
    let mut earliest = taken_at;
    let mut latest = taken_at;
    let mut cooldown = None;
    for mut source in applicable.iter().cloned() {
        let source_zone = source.zone.unwrap_or(zone);
        effective_source(&mut source, local_date_in_zone(taken_at, source_zone));
        if source
            .max_daily_doses
            .is_some_and(|limit| purpose == TimingPurpose::Record || limit > 0)
        {
            has_cycle_limit = true;
            let (start, end) = cycle_bounds(taken_at, source.dose_cycle, source_zone)?;
            earliest = earliest.min(start);
            latest = latest.max(end);
        }
        if let Some(hours) = source
            .min_hours_between_doses
            .filter(|hours| *hours > Decimal::ZERO)
        {
            let duration = hours
                .checked_mul(Decimal::from(3600))
                .and_then(|seconds| i64::try_from(seconds.ceil()).ok())
                .and_then(Duration::try_seconds);
            let start = duration
                .and_then(|duration| taken_at.checked_sub_signed(duration))
                .unwrap_or(NaiveDateTime::MIN);
            let end = duration
                .and_then(|duration| match purpose {
                    TimingPurpose::Record => Some(duration),
                    TimingPurpose::Dashboard => duration.checked_mul(2),
                })
                .and_then(|duration| taken_at.checked_add_signed(duration))
                .unwrap_or(NaiveDateTime::MAX);
            let (first, last) = cooldown.unwrap_or((taken_at, taken_at));
            cooldown = Some((first.min(start), last.max(end)));
            earliest = earliest.min(start);
            latest = latest.max(end);
        }
    }
    Ok(HistoryWindows {
        applicable: (has_cycle_limit || cooldown.is_some()).then_some((earliest, latest)),
        cooldown,
    })
}

fn history_scope(
    applicable: &[Source],
    other_schedules: &[Source],
    taken_at: NaiveDateTime,
    zone: chrono_tz::Tz,
    purpose: TimingPurpose,
) -> Result<Option<Condition>, ApiError> {
    let windows = history_windows(applicable, taken_at, zone, purpose)?;
    let Some((earliest, latest)) = windows.applicable else {
        return Ok(None);
    };
    let schedule_ids = applicable
        .iter()
        .filter(|source| source.kind == "schedule")
        .map(|source| source.id);
    let assignment_ids = applicable
        .iter()
        .filter(|source| source.kind == "person_medication")
        .map(|source| source.id);
    let applicable_ids = Condition::any()
        .add(medication_take::Column::ScheduleId.is_in(schedule_ids))
        .add(medication_take::Column::PersonMedicationId.is_in(assignment_ids));
    Ok(Some(
        Condition::any()
            .add(time_range(earliest, latest).add(applicable_ids))
            .add_option(windows.cooldown.map(|(start, end)| {
                time_range(start, end).add(
                    medication_take::Column::ScheduleId
                        .is_in(other_schedules.iter().map(|source| source.id)),
                )
            })),
    ))
}

#[derive(Default)]
struct HistorySourceIds {
    schedules: Vec<i64>,
    assignments: Vec<i64>,
}

impl HistorySourceIds {
    fn include(&mut self, source: SourceKey) {
        match source {
            SourceKey::Schedule(id) => self.schedules.push(id),
            SourceKey::Assignment(id) => self.assignments.push(id),
        }
    }

    fn condition(self) -> Condition {
        Condition::any()
            .add_option(
                (!self.schedules.is_empty())
                    .then(|| medication_take::Column::ScheduleId.is_in(self.schedules)),
            )
            .add_option(
                (!self.assignments.is_empty())
                    .then(|| medication_take::Column::PersonMedicationId.is_in(self.assignments)),
            )
    }
}

pub(super) async fn timing_allowed(
    db: &DatabaseTransaction,
    proposed: &ProposedTake,
) -> Result<bool, ApiError> {
    let assignments = person_medication::Entity::find()
        .in_tenant(proposed.selected.household_id)
        .filter(person_medication::Column::PersonId.eq(proposed.source.person_id))
        .filter(person_medication::Column::MedicationId.eq(proposed.source.medication_id))
        .filter(person_medication::Column::Active.eq(true))
        .filter(person_medication::Column::RetiredAt.is_null())
        .all(db)
        .await
        .map_err(OperationError::from)?;
    let schedules = schedule::Entity::find()
        .in_tenant(proposed.selected.household_id)
        .filter(schedule::Column::PersonId.eq(proposed.source.person_id))
        .filter(schedule::Column::MedicationId.eq(proposed.source.medication_id))
        .filter(schedule::Column::Active.eq(true))
        .filter(schedule::Column::RetiredAt.is_null())
        .all(db)
        .await
        .map_err(OperationError::from)?;
    let (related, other_schedules) = timing_sources(
        assignments
            .into_iter()
            .map(source_from_assignment)
            .chain(schedules.into_iter().map(source_from_schedule)),
        proposed.taken_at,
        proposed.zone,
    );
    let Some(scope) = history_scope(
        &related,
        &other_schedules,
        proposed.taken_at,
        proposed.zone,
        TimingPurpose::Record,
    )?
    else {
        return Ok(true);
    };
    let takes = medication_take::Entity::find()
        .in_tenant(proposed.selected.household_id)
        .filter(scope)
        .all(db)
        .await
        .map_err(OperationError::from)?;
    Ok(timing_block(
        &related,
        &takes,
        proposed.taken_at,
        proposed.zone,
        TimingPurpose::Record,
    )?
    .is_none())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TimingBlock {
    MaxReached,
    Cooldown(Option<i64>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TimingPurpose {
    Record,
    Dashboard,
}

fn timing_block(
    related: &[Source],
    takes: &[medication_take::Model],
    taken_at: NaiveDateTime,
    zone: chrono_tz::Tz,
    purpose: TimingPurpose,
) -> Result<Option<TimingBlock>, ApiError> {
    let applicable_schedules: HashSet<_> = related
        .iter()
        .filter(|source| source.kind == "schedule")
        .map(|source| source.id)
        .collect();
    let mut block = None;
    let mut future_spacing = false;
    for mut source in related.iter().cloned() {
        let zone = source.zone.unwrap_or(zone);
        effective_source(&mut source, local_date_in_zone(taken_at, zone));
        if let Some(max_doses) = source.max_daily_doses {
            let (start, end) = cycle_bounds(taken_at, source.dose_cycle, zone)?;
            let count = takes
                .iter()
                .filter(|take| {
                    take.schedule_id
                        .is_none_or(|id| applicable_schedules.contains(&id))
                })
                .filter(|take| {
                    take.taken_at
                        .is_some_and(|time| time >= start && time < end)
                })
                .count();
            if count >= max_doses.max(0) as usize {
                return Ok(Some(if block.is_some() {
                    TimingBlock::Cooldown(None)
                } else {
                    TimingBlock::MaxReached
                }));
            }
        }
        if let Some(hours) = source.min_hours_between_doses
            && hours > Decimal::ZERO
        {
            let minimum_seconds = hours.checked_mul(Decimal::from(3600));
            for time in takes.iter().filter_map(|take| take.taken_at) {
                let elapsed = taken_at - time;
                let seconds = Decimal::from(elapsed.num_seconds())
                    + Decimal::new(i64::from(elapsed.subsec_nanos()), 9);
                if purpose == TimingPurpose::Dashboard && time > taken_at {
                    future_spacing |= minimum_seconds.is_none_or(|minimum| {
                        minimum
                            .checked_add(minimum)
                            .is_none_or(|lookahead| seconds.abs() < lookahead)
                    });
                }
                if minimum_seconds.is_some_and(|minimum| seconds.abs() >= minimum) {
                    continue;
                }
                if purpose == TimingPurpose::Record {
                    return Ok(Some(TimingBlock::Cooldown(None)));
                }
                let minutes = minimum_seconds
                    .and_then(|minimum| minimum.checked_sub(seconds))
                    .and_then(|remaining| {
                        i64::try_from((remaining / Decimal::from(60)).ceil()).ok()
                    });
                block = Some(TimingBlock::Cooldown(match block {
                    Some(TimingBlock::Cooldown(previous)) => {
                        previous.zip(minutes).map(|(a, b)| a.max(b))
                    }
                    _ => minutes,
                }));
            }
        }
    }
    Ok(if future_spacing && block.is_some() {
        Some(TimingBlock::Cooldown(None))
    } else {
        block
    })
}

pub(crate) async fn dashboard_timing(
    tenant: &TenantTransaction,
    schedules: &[schedule::Model],
    assignments: &[person_medication::Model],
    now: DateTime<Utc>,
    zone: chrono_tz::Tz,
) -> Result<HashMap<(i64, i64), TimingBlock>, ApiError> {
    let now_utc = now.naive_utc();
    let active = assignments
        .iter()
        .cloned()
        .map(source_from_assignment)
        .chain(schedules.iter().cloned().map(source_from_schedule))
        .filter(|source| source.active && !source.retired);
    let (sources, other_schedules) = timing_sources(active, now_utc, zone);
    let source_groups: HashMap<_, _> = sources
        .iter()
        .chain(&other_schedules)
        .filter_map(|source| {
            SourceKey::parse(source.kind, source.id)
                .map(|key| (key, (source.person_id, source.medication_id)))
        })
        .collect();
    let mut groups = BTreeMap::<_, Vec<Source>>::new();
    for source in sources {
        groups
            .entry((source.person_id, source.medication_id))
            .or_default()
            .push(source);
    }
    let mut off_day_ids = HashMap::<_, Vec<i64>>::new();
    for source in other_schedules {
        off_day_ids
            .entry((source.person_id, source.medication_id))
            .or_default()
            .push(source.id);
    }
    let mut window_sources = BTreeMap::<HistoryWindow, HistorySourceIds>::new();
    for (group, related) in &groups {
        let windows = history_windows(related, now_utc, zone, TimingPurpose::Dashboard)?;
        if let Some(window) = windows.applicable {
            let ids = window_sources.entry(window).or_default();
            for source in related {
                if let Some(key) = SourceKey::parse(source.kind, source.id) {
                    ids.include(key);
                }
            }
        }
        if let (Some(window), Some(ids)) = (windows.cooldown, off_day_ids.remove(group)) {
            window_sources
                .entry(window)
                .or_default()
                .schedules
                .extend(ids);
        }
    }
    let mut takes_by_group = HashMap::<_, Vec<medication_take::Model>>::new();
    if !window_sources.is_empty() {
        let scope =
            window_sources
                .into_iter()
                .fold(Condition::any(), |scope, ((start, end), sources)| {
                    scope.add(time_range(start, end).add(sources.condition()))
                });
        let takes = medication_take::Entity::find()
            .in_tenant(tenant.scope().household_id)
            .filter(scope)
            .all(tenant.transaction())
            .await?;
        for take in takes {
            let source = take
                .schedule_id
                .map(SourceKey::Schedule)
                .or_else(|| take.person_medication_id.map(SourceKey::Assignment));
            if let Some(group) = source.and_then(|source| source_groups.get(&source)) {
                takes_by_group.entry(*group).or_default().push(take);
            }
        }
    }
    let mut result = HashMap::new();
    for (key, related) in groups {
        if let Some(reason) = timing_block(
            &related,
            takes_by_group.get(&key).map_or(&[], Vec::as_slice),
            now_utc,
            zone,
            TimingPurpose::Dashboard,
        )? {
            result.insert(key, reason);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn dashboard_block(
        related: &[Source],
        takes: &[medication_take::Model],
        now: NaiveDateTime,
        zone: chrono_tz::Tz,
    ) -> Result<Option<TimingBlock>, ApiError> {
        timing_block(related, takes, now, zone, TimingPurpose::Dashboard)
    }

    fn requires_timing_history(
        sources: &[Source],
        now: NaiveDateTime,
        zone: chrono_tz::Tz,
    ) -> bool {
        history_scope(sources, &[], now, zone, TimingPurpose::Record)
            .unwrap()
            .is_some()
    }

    fn test_source() -> Source {
        Source {
            kind: "schedule",
            as_needed: false,
            zone: None,
            person_schedule_id: None,
            id: 1,
            active: true,
            retired: false,
            person_id: 1,
            medication_id: 1,
            dose_amount: Some(Decimal::ONE),
            dose_unit: Some("tablet".to_string()),
            max_daily_doses: None,
            min_hours_between_doses: None,
            dose_cycle: None,
            source_dosage_option_id: None,
            schedule_type: None,
            schedule_config: None,
            start_date: None,
            end_date: None,
        }
    }

    #[test]
    fn timing_history_requires_effective_config_and_taper_limits() {
        let now = NaiveDate::from_ymd_opt(2026, 6, 15)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();
        let zone = chrono_tz::UTC;
        let mut source = test_source();
        assert!(!requires_timing_history(&[], now, zone));
        assert!(!requires_timing_history(&[source.clone()], now, zone));
        source.schedule_config = Some(json!({"max_daily_doses": 0}));
        assert!(requires_timing_history(&[source.clone()], now, zone));
        assert_eq!(source.max_daily_doses, None);
        source.schedule_type = Some(5);
        source.schedule_config = Some(json!({"taper_steps": [
            {"start_date": "2026-06-15", "end_date": "2026-06-15", "max_daily_doses": 0},
            {"start_date": "2026-06-16", "end_date": "2026-06-16", "min_hours": 4}
        ]}));
        assert!(requires_timing_history(&[source.clone()], now, zone));
        assert!(requires_timing_history(
            &[source.clone()],
            now + Duration::days(1),
            zone
        ));
        assert!(!requires_timing_history(
            &[source],
            now + Duration::days(2),
            zone
        ));
    }

    #[test]
    fn timing_history_preserves_zero_limits_and_cooldown_overrides() {
        let now = NaiveDate::from_ymd_opt(2026, 6, 15)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();
        let zone = chrono_tz::UTC;
        let mut source = test_source();
        for limit in [0, -1, 1] {
            source.max_daily_doses = Some(limit);
            assert!(requires_timing_history(&[source.clone()], now, zone));
        }
        source.max_daily_doses = None;
        for hours in [Decimal::ZERO, -Decimal::ONE] {
            source.min_hours_between_doses = Some(hours);
            assert!(!requires_timing_history(&[source.clone()], now, zone));
        }
        source.min_hours_between_doses = Some(Decimal::new(1, 2));
        assert!(requires_timing_history(&[source.clone()], now, zone));
        source.schedule_type = Some(0);
        source.schedule_config = Some(json!({"times": ["08:00"]}));
        assert!(!requires_timing_history(&[source.clone()], now, zone));
        source.max_daily_doses = Some(0);
        assert!(requires_timing_history(&[source], now, zone));
    }

    fn test_take(time: NaiveDateTime) -> medication_take::Model {
        medication_take::Model {
            id: 1,
            client_uuid: None,
            created_at: time,
            dose_amount: Some(Decimal::ONE),
            dose_unit: Some("tablet".to_string()),
            historical_entry: false,
            household_id: 1,
            person_medication_id: None,
            portable_id: "take-1".to_string(),
            recorded_alternate_stock: None,
            recorded_medication_name: None,
            schedule_id: Some(1),
            taken_at: Some(time),
            taken_from_location_id: None,
            taken_from_medication_id: None,
            updated_at: time,
        }
    }

    fn local_to_utc_naive(local: NaiveDateTime, zone: chrono_tz::Tz) -> NaiveDateTime {
        zone.from_local_datetime(&local)
            .earliest()
            .or_else(|| chrono_tz::GapInfo::new(&local, &zone).and_then(|g| g.end))
            .expect("local datetime resolves")
            .with_timezone(&Utc)
            .naive_utc()
    }

    fn independent_local_cycle_bounds(
        taken_at: NaiveDateTime,
        zone: chrono_tz::Tz,
    ) -> (NaiveDateTime, NaiveDateTime) {
        let local_dt = Utc.from_utc_datetime(&taken_at).with_timezone(&zone);
        let local_date = local_dt.date_naive();
        let midnight_start = local_date.and_hms_opt(0, 0, 0).unwrap();
        let midnight_end = (local_date + Duration::days(1))
            .and_hms_opt(0, 0, 0)
            .unwrap();

        let start_utc = zone
            .from_local_datetime(&midnight_start)
            .earliest()
            .or_else(|| chrono_tz::GapInfo::new(&midnight_start, &zone).and_then(|g| g.end))
            .expect("start midnight resolves")
            .with_timezone(&Utc)
            .naive_utc();

        let end_utc = zone
            .from_local_datetime(&midnight_end)
            .earliest()
            .or_else(|| chrono_tz::GapInfo::new(&midnight_end, &zone).and_then(|g| g.end))
            .expect("end midnight resolves")
            .with_timezone(&Utc)
            .naive_utc();

        (start_utc, end_utc)
    }

    #[test]
    fn dashboard_wait_uses_longest_spacing_and_rounds_up_partial_minutes() {
        let now = NaiveDate::from_ymd_opt(2026, 6, 15)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        let takes = vec![
            test_take(now - Duration::minutes(40)),
            test_take(now - Duration::minutes(20) + Duration::milliseconds(1)),
        ];
        let mut shorter = test_source();
        shorter.min_hours_between_doses = Some(Decimal::ONE);
        let mut longer = shorter.clone();
        longer.min_hours_between_doses = Some(Decimal::from(2));
        assert_eq!(
            timing_block(
                &[shorter.clone(), longer.clone()],
                &takes,
                now,
                chrono_tz::UTC,
                TimingPurpose::Record
            )
            .unwrap(),
            Some(TimingBlock::Cooldown(None))
        );
        assert_eq!(
            dashboard_block(
                &[shorter.clone(), longer.clone()],
                &takes,
                now,
                chrono_tz::UTC
            )
            .unwrap(),
            Some(TimingBlock::Cooldown(Some(101)))
        );
        longer.max_daily_doses = Some(1);
        assert_eq!(
            dashboard_block(&[shorter, longer], &takes, now, chrono_tz::UTC).unwrap(),
            Some(TimingBlock::Cooldown(None))
        );
    }

    #[test]
    fn overlapping_future_spacing_hides_the_dashboard_estimate() {
        let now = NaiveDate::from_ymd_opt(2026, 6, 15)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        let mut source = test_source();
        source.min_hours_between_doses = Some(Decimal::new(5, 1));
        let takes = [
            test_take(now - Duration::minutes(25)),
            test_take(now + Duration::minutes(33)),
        ];
        assert_eq!(
            dashboard_block(&[source], &takes, now, chrono_tz::UTC).unwrap(),
            Some(TimingBlock::Cooldown(None))
        );
    }

    #[test]
    fn cooldown_crosses_local_midnight_across_zones() {
        let zones = [
            chrono_tz::Europe::London,
            chrono_tz::America::New_York,
            chrono_tz::Australia::Lord_Howe,
            chrono_tz::America::Santiago,
        ];

        for zone in zones {
            let mut source = test_source();
            source.max_daily_doses = Some(2);
            source.min_hours_between_doses = Some(Decimal::from(6));

            let day1_2200_local = NaiveDate::from_ymd_opt(2026, 6, 15)
                .unwrap()
                .and_hms_opt(22, 0, 0)
                .unwrap();
            let take1_utc = local_to_utc_naive(day1_2200_local, zone);
            let takes = vec![test_take(take1_utc)];

            let day2_0200_local = NaiveDate::from_ymd_opt(2026, 6, 16)
                .unwrap()
                .and_hms_opt(2, 0, 0)
                .unwrap();
            let candidate1_utc = local_to_utc_naive(day2_0200_local, zone);
            let blocked = dashboard_block(&[source.clone()], &takes, candidate1_utc, zone).unwrap();
            assert_eq!(
                blocked,
                Some(TimingBlock::Cooldown(Some(120))),
                "At 02:00 Day 2 in {zone:?}, cooldown of 6h must block dose even though Day 2 dose count is 0"
            );

            let day2_0400_local = NaiveDate::from_ymd_opt(2026, 6, 16)
                .unwrap()
                .and_hms_opt(4, 0, 0)
                .unwrap();
            let candidate2_utc = local_to_utc_naive(day2_0400_local, zone);
            let allowed = dashboard_block(&[source], &takes, candidate2_utc, zone).unwrap();
            assert_eq!(
                allowed, None,
                "At 04:00 Day 2 in {zone:?}, 6h cooldown expired and Day 2 count is 0, so dose is allowed"
            );
        }
    }

    #[test]
    fn local_calendar_day_limit_blocks_after_cooldown_and_resets_at_midnight() {
        let zones = [
            chrono_tz::Europe::London,
            chrono_tz::America::New_York,
            chrono_tz::Australia::Lord_Howe,
            chrono_tz::America::Santiago,
        ];

        for zone in zones {
            let mut source = test_source();
            source.max_daily_doses = Some(1);
            source.min_hours_between_doses = Some(Decimal::from(4));

            let day1_1000_local = NaiveDate::from_ymd_opt(2026, 6, 15)
                .unwrap()
                .and_hms_opt(10, 0, 0)
                .unwrap();
            let take1_utc = local_to_utc_naive(day1_1000_local, zone);
            let takes = vec![test_take(take1_utc)];

            let day1_1600_local = NaiveDate::from_ymd_opt(2026, 6, 15)
                .unwrap()
                .and_hms_opt(16, 0, 0)
                .unwrap();
            let candidate1_utc = local_to_utc_naive(day1_1600_local, zone);
            let blocked = dashboard_block(&[source.clone()], &takes, candidate1_utc, zone).unwrap();
            assert_eq!(
                blocked,
                Some(TimingBlock::MaxReached),
                "At 16:00 Day 1 in {zone:?}, 6h > 4h cooldown has elapsed but max_daily_doses=1 blocks"
            );

            let day2_midnight_utc =
                local_midnight_utc(NaiveDate::from_ymd_opt(2026, 6, 16).unwrap(), zone).unwrap();
            let allowed = dashboard_block(&[source], &takes, day2_midnight_utc, zone).unwrap();
            assert_eq!(
                allowed, None,
                "At local midnight of Day 2 in {zone:?}, local calendar-day limit resets"
            );
        }
    }

    #[test]
    fn midnight_dst_transition_in_america_santiago() {
        let zone = chrono_tz::America::Santiago;

        let take_time_utc = NaiveDate::from_ymd_opt(2026, 9, 6)
            .unwrap()
            .and_hms_opt(2, 30, 0)
            .unwrap();

        let (start_utc, end_utc) = cycle_bounds_in_zone(take_time_utc, None, zone).unwrap();
        let expected_start_utc = NaiveDate::from_ymd_opt(2026, 9, 5)
            .unwrap()
            .and_hms_opt(4, 0, 0)
            .unwrap();
        let expected_end_utc = NaiveDate::from_ymd_opt(2026, 9, 6)
            .unwrap()
            .and_hms_opt(4, 0, 0)
            .unwrap();
        assert_eq!(
            (start_utc, end_utc),
            (expected_start_utc, expected_end_utc),
            "cycle_bounds_in_zone for 2026-09-05 in Santiago must end at 2026-09-06T04:00:00 UTC"
        );

        let mut source = test_source();
        source.max_daily_doses = Some(1);
        source.min_hours_between_doses = Some(Decimal::from(1));

        let takes = vec![test_take(take_time_utc)];

        let candidate_utc = NaiveDate::from_ymd_opt(2026, 9, 6)
            .unwrap()
            .and_hms_opt(3, 45, 0)
            .unwrap();
        let blocked = dashboard_block(&[source.clone()], &takes, candidate_utc, zone).unwrap();
        assert_eq!(
            blocked,
            Some(TimingBlock::MaxReached),
            "Dose at 02:30 UTC counts towards 2026-09-05 daily limit until 04:00:00 UTC"
        );

        let reset_utc = NaiveDate::from_ymd_opt(2026, 9, 6)
            .unwrap()
            .and_hms_opt(4, 0, 0)
            .unwrap();
        let allowed = dashboard_block(&[source], &takes, reset_utc, zone).unwrap();
        assert_eq!(
            allowed, None,
            "Daily limit must reset at 2026-09-06T04:00:00 UTC (local midnight transition)"
        );
    }

    #[test]
    fn cooldown_across_dst_transitions_uses_elapsed_utc_seconds() {
        {
            let zone = chrono_tz::Europe::London;

            let take_utc = NaiveDate::from_ymd_opt(2026, 3, 29)
                .unwrap()
                .and_hms_opt(0, 30, 0)
                .unwrap();
            let mut source = test_source();
            source.max_daily_doses = Some(5);
            source.min_hours_between_doses = Some(Decimal::from(2));
            let takes = vec![test_take(take_utc)];

            let candidate_1h_utc = NaiveDate::from_ymd_opt(2026, 3, 29)
                .unwrap()
                .and_hms_opt(1, 30, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source.clone()], &takes, candidate_1h_utc, zone).unwrap(),
                Some(TimingBlock::Cooldown(Some(60)))
            );

            let candidate_2h_utc = NaiveDate::from_ymd_opt(2026, 3, 29)
                .unwrap()
                .and_hms_opt(2, 30, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source], &takes, candidate_2h_utc, zone).unwrap(),
                None
            );

            let take_fall_utc = NaiveDate::from_ymd_opt(2026, 10, 25)
                .unwrap()
                .and_hms_opt(0, 30, 0)
                .unwrap();
            let mut source_fall = test_source();
            source_fall.max_daily_doses = Some(5);
            source_fall.min_hours_between_doses = Some(Decimal::from(1));
            let takes_fall = vec![test_take(take_fall_utc)];

            let cand_45m_utc = NaiveDate::from_ymd_opt(2026, 10, 25)
                .unwrap()
                .and_hms_opt(1, 15, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source_fall.clone()], &takes_fall, cand_45m_utc, zone).unwrap(),
                Some(TimingBlock::Cooldown(Some(15)))
            );

            let cand_60m_utc = NaiveDate::from_ymd_opt(2026, 10, 25)
                .unwrap()
                .and_hms_opt(1, 30, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source_fall], &takes_fall, cand_60m_utc, zone).unwrap(),
                None
            );
        }

        {
            let zone = chrono_tz::America::New_York;

            let take_utc = NaiveDate::from_ymd_opt(2026, 3, 8)
                .unwrap()
                .and_hms_opt(6, 30, 0)
                .unwrap();
            let mut source = test_source();
            source.max_daily_doses = Some(5);
            source.min_hours_between_doses = Some(Decimal::from(2));
            let takes = vec![test_take(take_utc)];

            let cand_1h_utc = NaiveDate::from_ymd_opt(2026, 3, 8)
                .unwrap()
                .and_hms_opt(7, 30, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source.clone()], &takes, cand_1h_utc, zone).unwrap(),
                Some(TimingBlock::Cooldown(Some(60)))
            );

            let cand_2h_utc = NaiveDate::from_ymd_opt(2026, 3, 8)
                .unwrap()
                .and_hms_opt(8, 30, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source], &takes, cand_2h_utc, zone).unwrap(),
                None
            );

            let take_fall_utc = NaiveDate::from_ymd_opt(2026, 11, 1)
                .unwrap()
                .and_hms_opt(5, 30, 0)
                .unwrap();
            let mut source_fall = test_source();
            source_fall.max_daily_doses = Some(5);
            source_fall.min_hours_between_doses = Some(Decimal::from(1));
            let takes_fall = vec![test_take(take_fall_utc)];

            let cand_45m_utc = NaiveDate::from_ymd_opt(2026, 11, 1)
                .unwrap()
                .and_hms_opt(6, 15, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source_fall.clone()], &takes_fall, cand_45m_utc, zone).unwrap(),
                Some(TimingBlock::Cooldown(Some(15)))
            );

            let cand_60m_utc = NaiveDate::from_ymd_opt(2026, 11, 1)
                .unwrap()
                .and_hms_opt(6, 30, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source_fall], &takes_fall, cand_60m_utc, zone).unwrap(),
                None
            );
        }

        {
            let zone = chrono_tz::Australia::Lord_Howe;

            let take_utc = NaiveDate::from_ymd_opt(2026, 10, 3)
                .unwrap()
                .and_hms_opt(15, 15, 0)
                .unwrap();
            let mut source = test_source();
            source.max_daily_doses = Some(5);
            source.min_hours_between_doses = Some(Decimal::from(1));
            let takes = vec![test_take(take_utc)];

            let cand_30m_utc = NaiveDate::from_ymd_opt(2026, 10, 3)
                .unwrap()
                .and_hms_opt(15, 45, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source.clone()], &takes, cand_30m_utc, zone).unwrap(),
                Some(TimingBlock::Cooldown(Some(30)))
            );

            let cand_60m_utc = NaiveDate::from_ymd_opt(2026, 10, 3)
                .unwrap()
                .and_hms_opt(16, 15, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source], &takes, cand_60m_utc, zone).unwrap(),
                None
            );

            let take_fall_utc = NaiveDate::from_ymd_opt(2026, 4, 4)
                .unwrap()
                .and_hms_opt(14, 15, 0)
                .unwrap();
            let mut source_fall = test_source();
            source_fall.max_daily_doses = Some(5);
            source_fall.min_hours_between_doses = Some(Decimal::from(1));
            let takes_fall = vec![test_take(take_fall_utc)];

            let cand_45m_utc = NaiveDate::from_ymd_opt(2026, 4, 4)
                .unwrap()
                .and_hms_opt(15, 0, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source_fall.clone()], &takes_fall, cand_45m_utc, zone).unwrap(),
                Some(TimingBlock::Cooldown(Some(15)))
            );

            let cand_60m_utc = NaiveDate::from_ymd_opt(2026, 4, 4)
                .unwrap()
                .and_hms_opt(15, 15, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source_fall], &takes_fall, cand_60m_utc, zone).unwrap(),
                None
            );
        }
    }

    #[test]
    fn weekly_and_monthly_dose_cycle_across_leap_day_and_year_boundary() {
        let zone = chrono_tz::UTC;

        {
            let mut source = test_source();
            source.dose_cycle = Some(1);
            source.max_daily_doses = Some(1);

            let take_leap = NaiveDate::from_ymd_opt(2024, 2, 29)
                .unwrap()
                .and_hms_opt(12, 0, 0)
                .unwrap();
            let takes = vec![test_take(take_leap)];

            let next_day = NaiveDate::from_ymd_opt(2024, 3, 1)
                .unwrap()
                .and_hms_opt(12, 0, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source.clone()], &takes, next_day, zone).unwrap(),
                Some(TimingBlock::MaxReached),
                "Weekly cycle must group 2024-02-29 and 2024-03-01 in the same week"
            );

            let next_week = NaiveDate::from_ymd_opt(2024, 3, 4)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source], &takes, next_week, zone).unwrap(),
                None
            );
        }

        {
            let mut source = test_source();
            source.dose_cycle = Some(2);
            source.max_daily_doses = Some(1);

            let take_leap = NaiveDate::from_ymd_opt(2024, 2, 29)
                .unwrap()
                .and_hms_opt(23, 0, 0)
                .unwrap();
            let takes = vec![test_take(take_leap)];

            let same_month = NaiveDate::from_ymd_opt(2024, 2, 29)
                .unwrap()
                .and_hms_opt(23, 30, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source.clone()], &takes, same_month, zone).unwrap(),
                Some(TimingBlock::MaxReached)
            );

            let new_month = NaiveDate::from_ymd_opt(2024, 3, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source], &takes, new_month, zone).unwrap(),
                None,
                "Monthly cycle must reset at 2024-03-01 00:00:00 across leap day"
            );
        }

        {
            let mut source = test_source();
            source.dose_cycle = Some(1);
            source.max_daily_doses = Some(1);

            let take_nye = NaiveDate::from_ymd_opt(2026, 12, 31)
                .unwrap()
                .and_hms_opt(18, 0, 0)
                .unwrap();
            let takes = vec![test_take(take_nye)];

            let new_years_day = NaiveDate::from_ymd_opt(2027, 1, 1)
                .unwrap()
                .and_hms_opt(9, 0, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source.clone()], &takes, new_years_day, zone).unwrap(),
                Some(TimingBlock::MaxReached),
                "Weekly cycle must span the year boundary for the same ISO week"
            );

            let next_week = NaiveDate::from_ymd_opt(2027, 1, 4)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source], &takes, next_week, zone).unwrap(),
                None
            );
        }

        {
            let mut source = test_source();
            source.dose_cycle = Some(2);
            source.max_daily_doses = Some(1);

            let take_nye = NaiveDate::from_ymd_opt(2026, 12, 31)
                .unwrap()
                .and_hms_opt(23, 0, 0)
                .unwrap();
            let takes = vec![test_take(take_nye)];

            let same_month = NaiveDate::from_ymd_opt(2026, 12, 31)
                .unwrap()
                .and_hms_opt(23, 45, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source.clone()], &takes, same_month, zone).unwrap(),
                Some(TimingBlock::MaxReached)
            );

            let new_month = NaiveDate::from_ymd_opt(2027, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap();
            assert_eq!(
                dashboard_block(&[source], &takes, new_month, zone).unwrap(),
                None,
                "Monthly cycle must reset at 2027-01-01 00:00:00 across year boundary"
            );
        }
    }

    #[test]
    fn applies_on_schedule_variants() {
        let mut source = test_source();
        source.start_date = Some(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
        source.end_date = Some(NaiveDate::from_ymd_opt(2026, 1, 31).unwrap());

        source.schedule_type = Some(0);
        assert!(!applies_on(
            &source,
            NaiveDate::from_ymd_opt(2025, 12, 31).unwrap()
        ));
        assert!(!applies_on(
            &source,
            NaiveDate::from_ymd_opt(2026, 2, 1).unwrap()
        ));
        assert!(applies_on(
            &source,
            NaiveDate::from_ymd_opt(2026, 1, 15).unwrap()
        ));

        source.schedule_type = Some(2);
        source.schedule_config = Some(json!({ "weekdays": ["monday", "wednesday"] }));
        assert!(applies_on(
            &source,
            NaiveDate::from_ymd_opt(2026, 1, 5).unwrap()
        ));
        assert!(!applies_on(
            &source,
            NaiveDate::from_ymd_opt(2026, 1, 6).unwrap()
        ));

        source.schedule_type = Some(3);
        source.schedule_config = Some(json!({ "dates": ["2026-01-10", "2026-01-20"] }));
        assert!(applies_on(
            &source,
            NaiveDate::from_ymd_opt(2026, 1, 10).unwrap()
        ));
        assert!(!applies_on(
            &source,
            NaiveDate::from_ymd_opt(2026, 1, 11).unwrap()
        ));

        source.schedule_type = Some(5);
        source.schedule_config = Some(json!({
            "taper_steps": [
                {
                    "start_date": "2026-01-05",
                    "end_date": "2026-01-07",
                    "amount": "5"
                }
            ]
        }));
        assert!(!applies_on(
            &source,
            NaiveDate::from_ymd_opt(2026, 1, 4).unwrap()
        ));
        assert!(applies_on(
            &source,
            NaiveDate::from_ymd_opt(2026, 1, 5).unwrap()
        ));
        assert!(applies_on(
            &source,
            NaiveDate::from_ymd_opt(2026, 1, 7).unwrap()
        ));
        assert!(!applies_on(
            &source,
            NaiveDate::from_ymd_opt(2026, 1, 8).unwrap()
        ));

        source.schedule_type = Some(6);
        source.schedule_config = None;
        assert!(applies_on(
            &source,
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap()
        ));
        assert!(!applies_on(
            &source,
            NaiveDate::from_ymd_opt(2026, 1, 2).unwrap()
        ));
        assert!(applies_on(
            &source,
            NaiveDate::from_ymd_opt(2026, 1, 3).unwrap()
        ));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(50))]

        #[test]
        fn prop_timing_block_separation(
            zone_idx in 0..4usize,
            min_hours in 1..=12i64,
            max_doses in 1..=4i32,
            day_of_year in 0..365i64,
            minute_of_day in 0..1440i64,
            take_minute_offsets in proptest::collection::vec(-2880..=120i64, 0..=8),
        ) {
            let zones = [
                chrono_tz::Europe::London,
                chrono_tz::America::New_York,
                chrono_tz::Australia::Lord_Howe,
                chrono_tz::America::Santiago,
            ];
            let zone = zones[zone_idx];

            let mut source = test_source();
            source.max_daily_doses = Some(max_doses);
            source.min_hours_between_doses = Some(Decimal::from(min_hours));
            source.dose_cycle = None;

            let base = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap().and_hms_opt(0, 0, 0).unwrap();
            let taken_at = base + Duration::days(day_of_year) + Duration::minutes(minute_of_day);

            let takes: Vec<medication_take::Model> = take_minute_offsets
                .into_iter()
                .map(|offset| test_take(taken_at + Duration::minutes(offset)))
                .collect();

            let (cycle_start_utc, cycle_end_utc) = independent_local_cycle_bounds(taken_at, zone);

            let takes_in_cycle = takes
                .iter()
                .filter_map(|t| t.taken_at)
                .filter(|&t| t >= cycle_start_utc && t < cycle_end_utc)
                .count();

            let nearest_take = takes
                .iter()
                .filter_map(|t| t.taken_at)
                .map(|time| (taken_at - time).num_seconds().unsigned_abs())
                .min();

            let expected = if takes_in_cycle >= max_doses as usize {
                Some("max_reached")
            } else if let Some(elapsed) = nearest_take {
                if elapsed < (min_hours * 3600) as u64 {
                    Some("cooldown")
                } else {
                    None
                }
            } else {
                None
            };

            let actual = dashboard_block(&[source], &takes, taken_at, zone)
                .expect("timing_block should succeed").map(|block| match block { TimingBlock::Cooldown(_) => "cooldown", TimingBlock::MaxReached => "max_reached" });

            prop_assert_eq!(actual, expected);
        }
    }
}
