# Core database relationships

This diagram shows the main relationships in the Rust application. Check
`migration/` for constraints, indexes, retention rules and row-level security.

```mermaid
erDiagram
    PEOPLE ||--o| ACCOUNTS : "has a sign-in"
    PEOPLE ||--o{ HOUSEHOLD_MEMBERSHIPS : participates
    HOUSEHOLDS ||--o{ HOUSEHOLD_MEMBERSHIPS : contains
    PEOPLE ||--o{ PERSON_HOUSEHOLD_APPROVALS : "is approved for care"
    HOUSEHOLDS ||--o{ PERSON_HOUSEHOLD_APPROVALS : receives
    PEOPLE ||--o{ PERSON_SCHEDULES : follows
    PEOPLE ||--o{ HEALTH_EVENTS : experiences
    HOUSEHOLDS ||--o{ HEALTH_EVENTS : records
    HOUSEHOLDS ||--o{ LOCATIONS : contains
    LOCATIONS ||--o{ MEDICATIONS : stores
    MEDICATIONS ||--o{ DOSAGES : offers
    PEOPLE ||--o{ SCHEDULES : follows
    PEOPLE ||--o{ PERSON_MEDICATIONS : uses
    MEDICATIONS ||--o{ SCHEDULES : supplies
    MEDICATIONS ||--o{ PERSON_MEDICATIONS : supplies
    SCHEDULES o|--o{ MEDICATION_TAKES : "is a recorded source"
    PERSON_MEDICATIONS o|--o{ MEDICATION_TAKES : "is a recorded source"
    MEDICATIONS o|--o{ MEDICATION_TAKES : "supplies recorded stock"
    LOCATIONS o|--o{ MEDICATION_TAKES : "identifies where taken"
```

## Accounts, people and households

An account provides sign-in for one person. A person can also have a health
record without a sign-in. Household membership carries the role for one
household. A separate care approval can share a person's health record
with a household. Self and guardian authority govern who can manage that
person's care. See [Accounts and households](adrs/0013-accounts-people-and-households.md)
and [Personal care history](adrs/0023-personal-care-history-and-guardian-access.md).

## Medication, stock and history

Locations hold household stock. A dosage is a reusable dose option for a
medication. Medication plans store the selected dose. A personal schedule
preserves clinical directions as care crosses households, while a household
uses its own stock to record administrations.

A medication take references a schedule or direct person-medication assignment.
It stores the dose and can retain the medication and location used at the
time. See [Inventory and care continuity](adrs/0014-household-inventory-and-personal-care.md)
and [Person-owned dose slots](adrs/0024-person-owned-dose-slots.md).
