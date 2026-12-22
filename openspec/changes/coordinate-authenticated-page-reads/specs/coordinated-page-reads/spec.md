## ADDED Requirements

### Requirement: Live page authority

Every adopted page SHALL use restricted credentials, preserve RLS and check live session, household, permissions and page-specific disclosure rights after waits. Browser presentation data SHALL be request-local.

#### Scenario: Authority changes during dashboard construction

- **WHEN** the viewer loses access or a displayed participant is suspended before the final check
- **THEN** the response contains no protected dashboard data and pending schedule refresh changes do not commit

#### Scenario: Consent changes

- **WHEN** another participant withdraws avatar consent before the final check
- **THEN** the dashboard omits their external avatar digest while retaining authorised clinical data

### Requirement: Dashboard compatibility

The dashboard SHALL retain selection, grouping, localisation, actions, navigation, cache and CSRF behaviour and preserve schedule refresh side effects and locks.

#### Scenario: Shared schedule needs refresh

- **WHEN** an authorised dashboard request refreshes a stale shared schedule
- **THEN** the schedule, pause, audit and API changes remain atomic and the response is released only after successful commit

#### Scenario: Dose refresh

- **WHEN** the browser requests a panel after recording a dose
- **THEN** the existing fragment contract and replay protection apply

### Requirement: Evidence for adoption

Each adopted page SHALL have a query regression test and independent security review. Measurements SHALL compare the same fixtures and build profile on disposable services, including database and signed-in browser timings with sample sizes and limitations.

#### Scenario: A page exceeds its target

- **WHEN** the measured cost exceeds the page goal
- **THEN** record the remaining work and review evidence before adoption without bypassing access checks
