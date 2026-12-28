## ADDED Requirements

### Requirement: Selective connection

The connector SHALL support personal consent for chosen categories and scopes.

#### Scenario: Membership lapse

- **GIVEN** a person has a working link
- **WHEN** the provider suspends access
- **THEN** sync pauses without manufacturing missing values or touching another connector.

### Requirement: Time and baseline

The adapter SHALL distinguish daily, interval, relative and sampled facts.

#### Scenario: Overnight sleep and a nap

- **GIVEN** a provider returns two sleep documents, a negative deviation and gaps in HRV
- **WHEN** the records are mapped
- **THEN** both periods, the local day, the relative sign and absent samples survive.

### Requirement: Corrections

The importer SHALL reconcile revisions atomically.

#### Scenario: Failed page

- **GIVEN** a daily score is recalculated
- **WHEN** the import fails before progress commits and is retried
- **THEN** one revised score and its contributors appear exactly once.

### Requirement: Private data

The service SHALL recheck subject and source permissions before each disclosure and write.

#### Scenario: Revocation

- **GIVEN** a different household member requests history while a connection is revoked
- **WHEN** queued work completes
- **THEN** the caller receives no private records, the pending write is refused and logs contain no health values.

### Requirement: Overlap

The service SHALL honour source provenance and source preferences.

#### Scenario: Overlapping activity

- **GIVEN** two services supply steps for the same period
- **WHEN** a daily total is displayed
- **THEN** the selected source supplies the total without summing both sources.
