## ADDED Requirements

### Requirement: Live authority for episode reads
The signed-in episode GET SHALL use restricted credentials and transaction-local RLS, retain session locking and verify current session, account, household, person and applicable consent before disclosing protected information. It SHALL keep platform access separate and MUST NOT reuse an authorisation decision across transactions.

#### Scenario: Access changes during a wait
- **WHEN** a session lock delays the read and the account becomes locked or inactive before acquisition
- **THEN** the request fails closed using fresh post-lock state and discloses no episode data

#### Scenario: Access changes between phases
- **WHEN** session expiry, revocation, a membership version or role change, removal of person access or withdrawal of consent invalidates a protected read
- **THEN** the read denies the affected disclosure with existing access semantics

### Requirement: Scoped episode presentation
The GET SHALL preserve the selected household, explicit route scope, shell and clinical output including update order, permissions and ETags. Display data SHALL remain local to its authorised request and scope.

#### Scenario: Different selected and routed households
- **WHEN** the route specifies a different household from the session selection
- **THEN** the page uses the authorised route scope without changing session selection or exposing foreign data

#### Scenario: Multiple updates
- **WHEN** ten updates and related rows are displayed
- **THEN** each permitted update appears once with its canonical ETag and existing controls

### Requirement: Whole-request cost
The GET SHALL enforce the verified whole-request call ceiling on the ten-update fixture and SHALL avoid per-update queries. The target is 20–25 calls or fewer subject to live authority requirements.

#### Scenario: A reduction is delivered
- **WHEN** a lower ceiling is demonstrated
- **THEN** the regression test enforces it and the comparison reports any remaining gap, safety constraints and matched signed-in navigation timings
