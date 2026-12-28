# Glossary

This glossary defines MedTracker's core domain language so model names, UI
copy, documentation, and business rules stay consistent.

UI components and presenters use these terms and consume server-side domain
objects rather than inventing parallel terminology. The
[bounded-context map](adrs/0009-bounded-context-map.md) defines which context
owns each concept.

Prefer these names in new code, UI copy, documentation, and tests.
Avoid introducing new patient, individual, plan, routine, stock, or dose-record
names unless the surrounding bounded context requires them.

## People and Care Terms

### Person

The individual receiving medication or being represented in MedTracker.

- `Person` is the canonical model and code term for the tracked individual.
- User-facing copy may say "person" or a specific relationship label when that
  is clearer.
- Avoid introducing parallel `Patient`, `Individual`, or `Subject`
  abstractions for this concept.

### Carer

A person with responsibility for supporting another person's care.

- Being described as a carer does not itself grant access.
- Use "carer", "parent", or another explicit relationship label in UI copy
  when that is clearer than a generic actor label.

### CarerRelationship

The descriptive record of care responsibility between a carer and a person
receiving care.

- `CarerRelationship` records the two people, relationship type, household,
  and whether that responsibility is active.
- It answers **who is responsible for whom**, not **what may this account do**.
- The current model names the care-recipient association `patient`, but
  `Person` remains the canonical domain term.
- Code must not infer authority from this record alone.

### Care Delegation

The transactional workflow that coordinates responsibility and authority.

- `CareDelegation::Assign` always creates or reactivates a
  `CarerRelationship`.
- When the carer has an account, assignment ensures household participation and
  a standalone self grant.
- Account-backed non-self delegation creates or validates the
  relationship-owned `PersonAccessGrant`; revocation deactivates the
  relationship and revokes only the grants that relationship owns.
- An account-backed self relationship uses a standalone self grant whose
  `carer_relationship` is absent. Deactivating the descriptive self
  relationship does not revoke that grant.
- Accountless delegation, including self delegation, creates no membership or
  grant. Revocation only deactivates the descriptive relationship.
- An independent manual grant is preserved and must be resolved explicitly
  when it conflicts with delegation changes.

## Connected health services

### Connected service

An external service that supplies health information. A **health connector** translates between that service and MedTracker.

### Connection

An authorised link between a **Person** and an **external profile**, the identity representing that person in a connected service. The **authorising account** belongs to the individual who granted access.

### Health observation

A recorded health fact about a **Person**. An **imported observation** arrives from an external source. A **measurement group** contains readings taken together, such as systolic and diastolic pressure.

### Provenance

The origin and circumstances of an observation. The **originating source** first recorded it. A **delivering source** passed it to MedTracker. A **preferred source** supplies the chosen view where sources overlap.

### Daily health summary

Information about a person's health for one local calendar date.

### Health session

A period of activity or observation, such as a workout or sleep period. A **time series** is an ordered sequence of samples. A **health recording** captures a signal such as an electrocardiogram.

### Historical import

Retrieval of observations from before synchronisation began. **Reconciliation** identifies new, repeated, corrected or withdrawn observations.

## Household time zone

The **household time zone** defines the local calendar day for everyone receiving
care in that household. A guardian viewing the record from elsewhere sees the
same care day. See [ADR 0028](adrs/0028-household-time-zone.md).

## Household Access Terms

### Pending invitation

An unaccepted, unrevoked household invitation whose expiry time has yet to
arrive. At its expiry time, it becomes **Expired**.

### HouseholdMembership

An account's participation in one household.

- Membership roles are `owner`, `administrator`, and `member`.
- Membership status is independent of a person's care relationship.
- Identity establishes the account; an active membership establishes the
  household in which that account is acting.

### PersonAccessGrant

The authority for one household membership to access one person.

- Access levels are `view`, `record`, and `manage`.
- A grant may expire or be revoked.
- A grant may be owned by a `CarerRelationship` or exist independently.
- Person-scoped authorization decisions authorize from active grants, not from
  relationship labels.
- Medication and inventory policies also recognize household `owner` and
  `administrator` governance and the narrow creator-owned, unlinked medication
  exception. Household governance roles are not the obsolete application-wide
  roles.

### Care Relationship Type

The descriptive responsibility recorded by `CarerRelationship`.

- Exact values are `parent`, `family_member`, `professional_carer`, and `self`.
- This value is separate from household membership role, person access level,
  and grant relationship metadata.

### Grant Relationship Metadata

The descriptive reason stored on a `PersonAccessGrant`.

- Exact values are `self`, `parent`, `family_member`, `carer`, and
  `professional`.
- The default access-level/metadata mappings are `parent` to `manage`/`parent`,
  `family_member` to `manage`/`family_member`, and `professional_carer` to
  `record`/`professional`.
- A valid explicit non-self access level overrides only the default access
  level. The mapped grant relationship metadata does not change.
- Account-backed self delegation always ensures a standalone
  `manage`/`self` grant rather than a relationship-owned grant. Care delegation
  does not currently create the `carer` grant metadata value.

## Medication Inventory Terms

### Supply

The inventory quantity for a medication.

- Use `Supply` as the umbrella domain term for inventory quantity.
- Use the more specific terms below for current quantity, last-restock
  quantity, or reorder thresholds.
- Prefer "Remaining Supply" over "Stock" in person- and carer-facing copy when
  the meaning is the amount left now.

### Remaining Supply (`medications.current_supply`)

The quantity left now, expressed in the inventory item’s own units.

- Decrements when a dose is recorded against that selected, tracked inventory
  source. A valid dose against untracked inventory does not change a quantity.
- Drives low- and out-of-stock logic.
- Should be shown in person- and carer-facing quantity displays.
- Prefer **Remaining Supply** or **units remaining** over generic **Stock**
  where the meaning is "what is left now".

### Supply at Last Restock (`medications.supply_at_last_restock`)

The value of `current_supply` immediately after the most recent restock.

Show a progress bar only when this reference quantity is positive and
remaining supply is known and between zero and the reference quantity,
inclusive. Divide remaining supply by the reference quantity. Otherwise omit
the bar and keep any known quantity and unit visible. Never substitute the
reorder threshold for a missing reference quantity.

### Reorder Threshold (`medications.reorder_threshold`)

The quantity at or below which replenishment is due.

### Supply status

Show the status in words alongside any known quantity and unit.

- **Untracked supply** means the remaining quantity is unknown. Never display
  it as zero.
- **Out of stock** means no supply remains. At zero this takes precedence
  over the low stock label.
- **Low stock** means a positive quantity remains at or below the reorder
  threshold.
- **In stock** means the remaining quantity exceeds the reorder threshold.

## Medication Catalogue Terms

### Medication

The canonical record for one medicine or product held by a household.

- Catalogue semantics include product names, dm+d identity, barcode, category,
  and selectable dose identity.
- Administration semantics include default schedule configuration, frequency,
  dose limits, minimum timing, and dose cycle.
- Inventory semantics include location, supply, restock, and reorder state.
- `Medication` is currently a shared persistence adapter for these contexts; it
  does not collapse Catalogue, Medication Administration, and Inventory into
  one bounded context.

### MedicationDosageOption

A selectable dose identity, regimen defaults, and optional inventory for a
medication.

- Dose amount, unit, and description belong to Catalogue semantics.
- Frequency, default maximum daily doses, default minimum hours between doses,
  and default dose cycle belong to Medication Administration semantics.
- `default_for_adults` and `default_for_children` belong to Medication
  Administration's age-based default-selection semantics.
- Optional dose-specific supply and threshold values belong to Inventory
  semantics.
- The model persists in the `dosages` table for compatibility.

## Medication Administration Terms

### Medication schedule

A person’s instructions for when and how much medication to take. A daily
schedule can run indefinitely or include an end date. The end date is the
last day with scheduled doses.

- A `Schedule` carries dose and timing snapshots for its active period and
  supports scheduled types plus the retained `prn` type.
- It is one source of medication administration.

### Dose amount

The quantity to take for one dose, expressed with its unit, such as one tablet.

### Daily dose slot

A named time in a person’s day, such as Breakfast or Bedtime. Several
medication schedules can use the same slot. Changing its time affects those
schedules together.

### Scheduled dose

One expected dose under a **medication schedule**, such as the dose at Breakfast
on Monday.

### Recorded dose

A dose recorded as taken, with the amount and time of administration.

### Dashboard language

- **Everyone** combines people in the current view. Identify the recipient
  on each card and in the next dose tray even when people share initials.
- **Take** records a dose for yourself. **Give** records one for someone else.
- **Now** and **Wait** are status labels. Now means the dose is available
  to record. Wait includes the full remaining duration when known.
- **Taken** marks a completed dose. Show the time it was recorded as taken.
- **Missed** marks a scheduled dose that is still open 30 minutes after its
  scheduled time, matching the missed-dose reminder grace period. Recording a
  dose still follows the usual rules.
- **Skipped** marks a dose with a recorded not-taken outcome.
- **Skip** opens a confirmation dialog for the selected scheduled dose on
  the dashboard. Only confirming the omission marks that dose as **Skipped**.
  Show it only when the user can record an outcome for that dose.

### Reminder

An optional notification that a scheduled dose is due or may have been missed.
**Schedule reminders** sets one default for all doses on a medication schedule.
Each eligible recipient can override it for themselves in **Notifications**.
Changing reminders leaves the dose times and recorded doses unchanged.

### PersonMedication

A direct routine or as-needed medication assignment without a schedule.

- `PersonMedication` remains distinct from `Schedule`.
- It is the second source of medication administration.

### MedicationTake

The persisted record of one completed administration event.

- A take has exactly one source: `Schedule` or `PersonMedication`.
- It stores the administered dose and selected inventory source as history.
- Persisted takes are immutable.
- UI copy may use "dose" or "administration" where clearer, but code should
  not introduce a second model name.
- Avoid introducing a separate `DoseRecord` model name unless an ADR changes
  the persistence boundary.

## Household Export and Restore Terms

### Restore from a MedTracker export

Load records from a MedTracker export file into a household, preserving links
such as the **Schedule** or **PersonMedication** associated with a restored
**MedicationTake**.

Use **Restore from a MedTracker export** in user-facing copy in place of
**portable import**.

## Proposed Record Lifecycle Terms

The terms in this section describe an unimplemented design for Medication,
Person, and Location roots. Only Schedule and PersonMedication retirement is
available today. See the [proposal](operations/record-lifecycle.md) for the
current status.

### Retirement

A proposed reversible lifecycle transition for a Medication, Person, or
Location root.

- Retirement moves a root to logical cold storage and excludes it from active
  selectors and future activity while preserving authorized historical access.
- Retirement must not cascade to dependent records beyond the root-specific
  lifecycle rules in the [record lifecycle proposal](operations/record-lifecycle.md).

### Logical cold storage

A proposed lifecycle and visibility state for a retired root. It would use the
existing database rather than a separate storage tier.

- Retired roots remain resolvable to authorized historical, administrative,
  reporting, sync, export/import, and restoration workflows with a retired
  label.

### Reactivation

The proposed transition that would return one selected retired root to active
state.

- Reactivation changes only that root and must not cascade to dependent records.
- It never silently restores schedules, assignments, stock placement,
  memberships, or care relationships.

## Health and Medication Safety Terms

### Blood pressure reading

A person's systolic and diastolic pressure measured together, with an optional
pulse and the time of the observation.

### Reading photo

The part of a monitor photograph the recorder keeps with a blood pressure
reading. A person or carer can compare it with the recorded values, including
after a correction.

### HealthEvent

A recorded illness or suspected side-effect episode for a person.

- Event kinds are `illness` and `suspected_side_effect`.
- An episode has a start date and optional end date (`ended_on`), and may carry
  optional start/end times (`started_time`, `ended_time`, `time_zone`), tags,
  severity, clinician and practice context, provenance source, notes, and action
  taken. Date-only episodes keep absent times as `NULL` rather than inventing
  `00:00`.
- An episode may reference associated medications, chronological
  `HealthEventEntry` updates, eligible completed as-needed `MedicationTake`
  links, related episodes, and `Condition`s without becoming medication
  administration history.
- Closing, unlinking, or deleting an episode never mutates `MedicationTake`
  records, inventory **Supply**, or linked `Condition` lifecycles.

### HealthEventEntry

A chronological update recorded inside a `HealthEvent` episode.

- Entry kinds are `note` (a person or carer note), `observation` (a symptom or
  measurement reading with optional kind, value, unit, and `manual`, `device`,
  or `clinician` source), and `care_contact` (a care visit or contact such as a
  GP visit, clinic visit, phone call, urgent care, hospital, or pharmacy visit
  with optional clinician, practice, and action taken).
- A care action records the selected code, the deployment jurisdiction and
  the wording shown when the person selected it. The free-text outcome stays
  separate. Older contacts without a selection keep their original wording.
- Each entry has an `occurred_on` date and optional `occurred_time`; date-only
  entries never receive an invented time.
- Appending an entry requires `Record` access, whereas editing or removing an
  existing entry requires `Manage` access.

### Condition

A long-term or tracked health condition recorded for a person independently of
individual episodes.

- Carries an independent `activity_status` (`active`, `in_remission`,
  `resolved`, `ruled_out`), `certainty` (`suspected`, `reported`, `confirmed`),
  and `provenance` (`patient_reported`, `carer_reported`,
  `clinician_documented`, `imported`), along with optional dates, clinician and
  practice context, and notes.
- Episodes may link to one or more `Condition`s for context without making
  automated diagnostic claims, and closing or deleting an episode never alters
  a linked `Condition`.

### MedicationReviewPrompt

The practitioner-review state created for a detected medication interaction.

- A prompt retains an immutable snapshot of the evidence that produced it.
- Review status and practitioner acknowledgement belong to Health and
  Medication Safety, not Medication Catalogue.

## Supporting Capability Terms

### Report and Insight

A read-only projection or derived interpretation of records owned by domain
contexts.

- `Reports::*` owns report-specific calculations and presentation records.
- `SmartInsights::*` owns detector results derived from administration,
  inventory, health, and safety records.
- Neither capability owns or writes back the source facts it reads.

### Notification Preference

A person's choices for reminder and stock-notification delivery.

- Notifications own preferences, subscription and delivery mechanics,
  delivery deduplication, and push transport.
- The context that produces an administration or inventory outcome retains
  ownership of the event that triggered a notification.

### Weekly Recap

An optional household email that links to a signed-in review of the previous
week’s recorded doses, missed doses and stock changes. The review also shows
refills to arrange based on current supply. Each recipient opts in separately
for each household.

## Usage Guidance

- Use **Remaining Supply** where users need to know what is left now.
- Use **Reorder Threshold** for the level that triggers low-stock behavior.
- Use **Schedule** for date-bounded administration sources, including the
  retained `prn` type, not **Plan** or **Routine** in new code.
- Use **MedicationTake** for persisted administration records, not
  **DoseRecord** in new code.
- Use **CarerRelationship** for responsibility and **PersonAccessGrant** for
  authority; use **Care Delegation** for the workflow that coordinates them.
