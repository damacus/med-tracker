# Authenticated interaction demand

## Purpose

Reduce repeated signed-in work from a user action through the final usable result while preserving clinical and access behaviour.

## ADDED Requirements

### Requirement: Medication management
The browser SHALL avoid fetching an authorised result twice and SHALL request only the form content it will display for inline actions.

#### Scenario: Edit or move
- **WHEN** an enhanced edit or move succeeds
- **THEN** the browser requests the saved detail once, including any move notice and filter state

#### Scenario: Option save
- **WHEN** an option is created, updated or removed from the management panel
- **THEN** show current options and dependent medication information without a document reload or duplicate list read

#### Scenario: Inline form
- **WHEN** a management panel opens
- **THEN** deliver its authorised content without unrelated layout markup and retain keyboard operation

#### Scenario: Fallback
- **WHEN** JavaScript is absent or the request fails
- **THEN** preserve native form behaviour, validation, conflicts and access denial and never automatically repeat an uncertain write

### Requirement: Profile navigation
Successful household profile saves SHALL reuse valid current navigation when available.

#### Scenario: Same context
- **WHEN** a fresh response contains navigation for the current session and household
- **THEN** update the dock without a second navigation request

#### Scenario: Uncertain context
- **WHEN** navigation is missing, stale or belongs to another context
- **THEN** prevent stale replacement and retain safe refresh or access recovery

### Requirement: Dashboard dose
The system SHALL avoid redundant work during the post-commit dashboard update.

#### Scenario: Enhanced recording
- **WHEN** the dose is committed and the refresh stream completes
- **THEN** show fresh authorised stock and dose state with the same selection and grouping and no second mutation

#### Scenario: Revocation after commit
- **WHEN** the viewer loses access before the refresh
- **THEN** withhold protected content and preserve the committed outcome

### Requirement: Evidence
Every adopted interaction SHALL retain live authorisation, RLS, CSRF, replay and clinical checks and have comparable before and after evidence.

#### Scenario: Full journey
- **WHEN** a representative action runs on disposable fixtures
- **THEN** count browser requests, document navigations and database callbacks through the final rendered state, including redirects and streamed work, and report limitations
