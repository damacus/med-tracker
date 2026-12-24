# Dashboard dose panel rendering

## Purpose

Limit translation data sent to the fragment and keep full document rendering intact.

## ADDED Requirements

### Requirement: Dashboard dose panel rendering

Dose refresh SHALL avoid unrelated translations and still recheck membership, actor and recipient access after commit.

#### Scenario: Dashboard dose panel rendering under load

- **WHEN** an enhanced dose save refreshes the panel
- **THEN** the correct localised grouping, stock and selection appear, or the panel is withheld on lost access
