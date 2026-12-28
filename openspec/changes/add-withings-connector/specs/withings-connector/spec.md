## ADDED Requirements

### Requirement: Verified identity

The service SHALL require consent for one identified person and an allowed selection.

#### Scenario: Wrong profile on a shared scale

- **GIVEN** two people share a scale
- **WHEN** the second person authorises an already linked profile
- **THEN** the connection is refused without identifying the other person or importing a reading.

### Requirement: Guardian access

The service SHALL require live authority and independently verified profile support.

#### Scenario: Withdrawal during sync

- **GIVEN** a guardian has authorised a child profile
- **WHEN** their declaration ends during a network call
- **THEN** no records are committed and further work stops.

### Requirement: Replay and rollback

The importer SHALL apply observations and progress atomically by provider identity and revision.

#### Scenario: Interrupted backfill

- **GIVEN** a previous page has committed
- **WHEN** the next page rolls back and is retried with overlapping results
- **THEN** the cursor covers only committed data and each reading appears once.

### Requirement: Health data coverage

The service SHALL preserve precision, original units, source dates and distinct point, summary, interval, series and recording shapes.

#### Scenario: Gaps in samples

- **GIVEN** two sleep periods and a series with missing samples
- **WHEN** history is retrieved
- **THEN** both sessions remain distinct and gaps are distinguishable from zero.

### Requirement: Disclosure

The service SHALL enforce provider restrictions before returning observations or their derivatives.

#### Scenario: Shared household

- **GIVEN** an adult connects privately
- **WHEN** another household member or an integration token requests reports or a snapshot
- **THEN** no restricted data, derived figure or connection details are disclosed.

### Requirement: Operational controls

A person SHALL be able to review last success, retry, disconnect and erase their imported data.

#### Scenario: Erasure during work

- **GIVEN** a worker holds a fetched page
- **WHEN** the person deletes their imported data
- **THEN** the worker cannot repopulate it and no credentials or clinical values appear in diagnostics.

### Requirement: Automatic delivery

The service SHALL process authorised notifications and recover missed changes.

#### Scenario: Duplicate notification

- **GIVEN** a simulated reading is recorded
- **WHEN** two callbacks arrive before the worker runs
- **THEN** one observation appears in personal history without a deployment.

### Requirement: Source reconciliation

The importer SHALL preserve evidence of origin independent of delivery route.

#### Scenario: Similar manual entry

- **GIVEN** two sources report identical values and times
- **WHEN** no common original identity is available
- **THEN** the system keeps distinct identities and avoids speculative merging.
