# Browser medication write demand

## Purpose

Control database demand for browser medication writes while retaining live access decisions and exactly the existing clinical effects.

## ADDED Requirements

### Requirement: Dose submissions
The system SHALL reduce avoidable database calls on authenticated dashboard and medication dose submissions without changing dose rules or replay semantics.

#### Scenario: Accepted dose
- **GIVEN** an authorised viewer and eligible assignment and stock
- **WHEN** the viewer records a valid dose
- **THEN** the command records one take and the correct stock change together with required audit and sync effects

#### Scenario: Scheduled and shared sources
- **GIVEN** a dose tied to a particular person, prescription, eligible stock and occurrence
- **WHEN** the submitted source, amount, unit, time, occurrence version or current approval no longer matches
- **THEN** preserve the existing denial or conflict and never silently apply the dose to another source or occurrence

#### Scenario: Repeated or failed command
- **GIVEN** a previously accepted submission or a failure before commit
- **WHEN** the command is retried or rolls back
- **THEN** the existing replay outcome is preserved and there is no duplicate deduction or partial write

### Requirement: Manual stock adjustment
The system SHALL reduce redundant stock work while preserving version preconditions and locked authorisation.

#### Scenario: Current versus stale form
- **GIVEN** an authorised viewer with an adjustment form
- **WHEN** the submitted version is current
- **THEN** the expected quantity and required history are committed atomically
- **AND** reusing a stale version cannot overwrite a subsequent change

#### Scenario: Missing versions and allocation limits
- **GIVEN** a visible stock record and a manager
- **WHEN** the original version is absent
- **THEN** return the existing precondition-required response
- **AND** option tracking and allocation floors remain enforced for versioned commands

### Requirement: Write admission and accounting
Each adopted route SHALL retain CSRF protection, live session and tenant checks, restricted RLS and a measured request budget.

#### Scenario: Revoked or foreign access
- **GIVEN** a signed-in viewer whose authority is no longer valid or who requests another household's record
- **WHEN** the write is attempted
- **THEN** the command fails without disclosing foreign records or committing clinical changes

#### Scenario: Authority changes in flight
- **GIVEN** the initial lookup succeeded
- **WHEN** the session is revoked before tenant validation or membership is lost before command lock acquisition
- **THEN** recheck authority and refuse the mutation without stock, take, audit or sync effects

#### Scenario: Comparable counts
- **GIVEN** equivalent synthetic fixtures and restricted runtime credentials
- **WHEN** comparing each write with its baseline
- **THEN** the evidence reports sample sizes and callback counts separately from any follow-up GET or streamed body and records independent security review
