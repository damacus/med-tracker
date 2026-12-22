# Spec Delta

## Purpose

Keep signed-in MedTracker pages responsive as households and request volume grow. Make performance regressions visible without weakening live access checks or exposing private records.

## ADDED Requirements

### Requirement: Whole-request database accounting

The benchmark SHALL report database work for each complete signed-in request and make repeated operations attributable to named application stages.

#### Scenario: Reproducible baseline

- **GIVEN** a pinned revision, an isolated PostgreSQL 18 fixture, restricted runtime credentials and a signed-in session
- **WHEN** each request in the budget table runs after warm-up
- **THEN** record response correctness, request-scoped SeaORM operation count, cumulative database time, server elapsed time and client time through receipt of the body
- **AND** separate authentication, household setup, shared layout, page-specific reads and unattributed operations so each callback counts exactly once
- **AND** report standalone navigation and fragments separately without adding them to a full-page count.

#### Scenario: Concurrent requests and diagnostic privacy

- **GIVEN** two sessions belonging to different households making overlapping requests, including a rejected request
- **WHEN** the diagnostic collects operation groups
- **THEN** each request has independent totals that reconcile with the request accumulator
- **AND** output excludes SQL text, bind values, tokens, names, identifiers, raw URLs, clinical data and free text
- **AND** the HTTP result, audit behaviour and existing telemetry remain intact.

### Requirement: Page query budgets and growth limits

CI SHALL enforce the last verified per-scenario ceiling on fixed fixtures. Use the proposed [milestones](../../design.md#page-budgets) to guide optimisation. Adopt a lower ceiling only after equivalent behaviour and measurement are demonstrated.

#### Scenario: Detecting a regression

- **GIVEN** a repeatable baseline for a named fixture and an approved ceiling
- **WHEN** a run exceeds that ceiling
- **THEN** the check fails with the scenario, observed and allowed counts and stage deltas
- **AND** changing the ceiling requires recorded evidence and review.

#### Scenario: Cost as records grow

- **GIVEN** the same authorised viewer and fixture with one, five and ten updates on one episode
- **WHEN** the detail page is loaded
- **THEN** its query count stays constant across nonempty sizes and update ordering, content and ETags match the reference responses
- **AND** the zero-update case is measured separately.

#### Scenario: Other collection sizes

- **GIVEN** otherwise identical small and large lists within one page of people, medications or scheduled doses
- **WHEN** the same viewer loads each page
- **THEN** rendering introduces no per-row reads and returns the expected visible records and actions.

### Requirement: Live permissions and clinical integrity

Every optimisation SHALL retain restricted credentials, RLS, account and session checks, tenant and person permissions, consent, audit and transaction semantics. Decisions SHALL NOT be cached across requests.

#### Scenario: A permission changes during a request

- **GIVEN** an authorised request paused before an existing access check
- **WHEN** a concurrent transaction commits a lockout, deactivation, revocation or permission change before that check, or the session expires
- **THEN** the request enforces the same denial or fallback as the reference implementation and exposes no newly forbidden data
- **AND** where existing locks serialise the operations, the next request observes the committed change.

#### Scenario: Independent household selections

- **GIVEN** two sessions on one account with different active households
- **WHEN** one selected membership is revoked
- **THEN** explicit access to the revoked profile scope returns 404, implicit profile falls back only to a sole eligible household and each session's navigation reflects its own live selection
- **AND** inaccessible people, avatars and administration actions stay hidden.

#### Scenario: Failures and writes remain safe

- **GIVEN** a failed lookup or a retried dose submission through a shared path
- **WHEN** the operation fails or repeats
- **THEN** the existing error contract, rollback, idempotency, stock deduction, audit and outbox guarantees remain unchanged.

### Requirement: Measured capacity

The benchmark SHALL report the offered and achieved load, per-route latency distributions, failure rate, pool waits and timeouts, and resource use for a fixed workload on documented hardware.

#### Scenario: Initial capacity objective

- **GIVEN** 100 independent active sessions following the workload in the design
- **WHEN** a steady-state run completes
- **THEN** assess each route against server p50 below 50 ms, p95 below 150 ms and p99 below 300 ms
- **AND** assess the workload against fewer than 0.1% failed requests, zero connection pool timeouts and zero isolation or correctness failures
- **AND** report any miss and its evidence without claiming untested capacity.

#### Scenario: Scaling beyond the initial objective

- **GIVEN** a stable passing run at the preceding level
- **WHEN** the same workload is exercised at 250 and then 500 active sessions
- **THEN** report the highest passing level, any first failing level, and the limiting resource if evidenced
- **AND** stop escalation on a failed level or any safety failure.
