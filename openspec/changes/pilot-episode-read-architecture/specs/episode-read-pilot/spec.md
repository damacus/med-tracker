## Purpose

Evaluate a signed-in episode page implementation against the existing behaviour and the cost of the entire request.

## ADDED Requirements

### Requirement: No loss of live authority
The pilot SHALL use restricted runtime credentials, tenant RLS, active session locks and fresh post-wait checks. It SHALL preserve the reference clinical data, query error precedence, consent and independently evaluated permissions.

#### Scenario: Change during a read
- **WHEN** a lock wait or phase transition allows revocation, account lockout, expiry, loss of participation, a guardian change or consent withdrawal to become visible
- **THEN** every affected disclosure is rejected or omitted at least as strictly as the reference, without stale controls

#### Scenario: Unchanged authority
- **WHEN** an authorised household member opens a ten-update episode
- **THEN** the same content, order, ETags, forms and controls appear without extra fetches or selection changes

### Requirement: Evidence before adoption
The pilot SHALL compare the full document request on pinned builds and distinguish instrumented calls, statements and protocol exchanges. It SHALL report lock and pool costs and separately measure browser readiness with a control route.

#### Scenario: Adoption decision
- **WHEN** the pilot exceeds 40 instrumented calls on the reference fixture, regresses functionality or fails security review
- **THEN** the reference stays in place and the decision records the observed constraints

#### Scenario: Candidate qualifies for review
- **WHEN** the pilot uses at most 40 instrumented calls without a correctness regression
- **THEN** adoption requires independent review of comparative results, concurrency and maintenance costs, with explicit justification above 25
