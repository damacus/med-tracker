# ADR 0028 — The household owns the care time zone

- Status — Accepted direction, implementation and verification pending
- Date — 2026-12-17

## Context

A guardian in London records a dose for a Paris household at 23:30 London
time on 11 December. In Paris it is already 00:30 on 12 December. If each
viewer uses their profile or device clock to decide which day contains the
dose, two carers can disagree about whether it was taken today.

## Decision

The household owns the named time zone that defines its care calendar.
Everyone receiving care in that household shares it. Use it for today,
local date ranges and the default local time for new care entries. Use
the zone rules for the date concerned, including daylight saving changes.

An account can retain its display preferences. Neither a viewer preference
nor a separate person override determines the household care day. A person
can still own their [named dose slots](0024-person-owned-dose-slots.md).

Keep the original dates and attribution of [personal care history](0023-personal-care-history-and-guardian-access.md).
A move, a change of guardian or a different viewer must not change a past
care day. Preserve explicit observation times, offsets, zones and local dates
as recorded. Keep a date without a recorded time as a date. When records
span households, retain each record's source context without disclosing
unrelated household information.

## Relationship to scheduling decisions

For new household schedules, capture the household zone for dose dates,
occurrences and safety calculations. This supersedes the creating account
default in [ADR 0014](0014-household-inventory-and-personal-care.md) and
clarifies the schedule zone in [ADR 0024](0024-person-owned-dose-slots.md).
An existing schedule keeps its recorded timing and provenance. Changing a
household setting or viewing a shared plan from another household must never
silently retime a dose. Any transition requires a separate authorised revision
and safety review.

## Consequences

Web and native clients need the same calendar rules. Check the source of
existing time defaults before changing behaviour. This decision does not
migrate historical data or alter permissions, reminder preferences or
recorded dose outcomes.

Verify that both viewers find the example dose on 12 December. Exercise
short and long days at daylight saving transitions, a date-only journal
entry, a reading with an explicit observation zone and a household move.
Where older records lack the original zone, document the missing evidence
before choosing any conversion rule.

Administrations and dose outcomes saved before the timeline migration may
contain a UTC instant without its original local zone. The timeline uses and
labels the stored UTC instant in that case. It groups single-day outcomes
under their recorded intended date and shows the UTC date alongside the
scheduled clock when the two dates differ.

The timeline uses the person's most recently joined active household to
determine today. When there is no active household, it uses UTC. Each past
record keeps its own date regardless of the calendar used for today.

[Health timeline decision record](https://linear.app/damacus/issue/MED-6)
