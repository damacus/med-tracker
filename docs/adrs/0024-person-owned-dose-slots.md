# ADR 0024 — Daily schedules follow the person’s named dose slots

- Status — Accepted direction
- Date — 2026-12-06

## Context

A person may take several medications at Breakfast. Keeping an independent
clock time for every schedule requires editing each schedule when their routine
changes. A carer’s preferred notification times can also differ from the times
when the person in their care takes medication.

## Decision

Daily schedules can refer to the person’s Breakfast, Lunch, Tea time and
Bedtime slots. The person or an authorised guardian can change these times
under the clinical authority rules in [ADR 0014](0014-household-inventory-and-personal-care.md).
A change moves future scheduled doses and any affected dose that is still open
today. Prior dates and doses with recorded outcomes keep their original times.
A slot used by a current schedule needs a time.

Selected slots keep their occurrence identity across edits on the same date.
Removing a slot leaves any recorded outcome in history. Selecting it again on
the same date keeps the original occurrence identity.

When a named-slot schedule has no explicit limit, the selected slot count
sets the dose limit. An explicit limit must allow every selected slot.

Medication schedules provide the default for due and missed reminders. Each
eligible recipient can override that default for themselves. Their notification
preferences still control which categories they receive. If a dose moves to a
future time after its original due reminder was sent, a reminder can go out at
the new time.

Household clients read and replace all four personal times at
`/api/v1/households/{household_id}/people/{id}/dose_slots`. Both operations
require current management access. A replacement supplies the revision read
by the client. A stale revision returns HTTP 409. The same transaction and
guardian checks as the browser apply to changes across schedules.

## Consequences

Changing one named slot can change multiple schedules. Authorisation, schedule
revisions, dose projection and reminder delivery must account for the same
change. Under [ADR 0028](0028-household-time-zone.md), new household schedules
capture the household zone for dose dates and times. Existing schedules keep
their recorded timing until explicitly revised. Existing
daily schedules can adopt named slots when their times match unambiguously.
Other schedules retain their explicit times. Before a schedule has a canonical
personal plan, its times also stay explicit if the person has another active or
suspended household membership. This preserves the current execution while the
person's sharing authority is resolved.

Portable v2 and v3 preserve saved slots and timing history, including the
encrypted household export. Portable v1 carries the resolved schedule times.
