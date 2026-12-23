# Authenticated browser requests

## Purpose

Control the database work a signed-in browser causes while retaining current access decisions for every private response.

## ADDED Requirements

### Requirement: Private portrait delivery
Portrait reads SHALL reduce database callbacks on the populated fixture and preserve live viewer and subject checks and private response handling.

#### Scenario: Multiple portraits
- **GIVEN** an authorised viewer and several people with distinct uploads
- **WHEN** the viewer loads their portraits
- **THEN** each image matches the person and the total callbacks fall against the same baseline

#### Scenario: Access changes
- **GIVEN** a foreign household or a viewer who loses access or whose requested attachment changes during retrieval
- **WHEN** the endpoint would disclose an image
- **THEN** the previous bytes are withheld and the browser can use its fallback
- **AND** both account and person photos retain private no-store handling

### Requirement: Weight trend refresh
The browser SHALL avoid fetching the same already rendered direction chart on initial display when current privacy state allows reuse.

#### Scenario: Fresh direction chart
- **GIVEN** a direction-only page with a valid chart
- **WHEN** it becomes ready
- **THEN** the browser verifies current state without a redundant chart request and displays no numeric readings

#### Scenario: Changed chart inputs
- **GIVEN** a direction chart in the initial document
- **WHEN** a new or corrected reading changes the visible direction projection before its freshness check
- **THEN** the browser withholds the obsolete result or obtains a fresh authorised chart even if the preference stamp matches

#### Scenario: Other representations and audits
- **GIVEN** numeric display, a confirmation screen or a resumed view
- **WHEN** the browser requests the page or a chart
- **THEN** numeric data stays behind the required checks, confirmation reveals no chart and each actual chart disclosure has its required audit
- **AND** an audit failure rolls back the transaction and prevents disclosure

#### Scenario: Stale trend
- **GIVEN** an invalidated preference, changed viewer or failed access check
- **WHEN** the chart is checked or the page resumes
- **THEN** stale content stays unavailable until current authorised data can be displayed

### Requirement: Notification controls
The profile SHALL avoid loading push configuration for an inactive notification panel.

#### Scenario: Default profile
- **GIVEN** a signed-in user on the personal tab
- **WHEN** the page loads
- **THEN** it sends no push configuration or subscription status request

#### Scenario: Opening notifications
- **GIVEN** an authorised user with notification controls
- **WHEN** they open the panel directly or through tab navigation
- **THEN** current status is loaded without overlapping duplicate requests and a failure cannot enable unverified actions
- **AND** the CSRF-protected status POST only runs for an existing subscription

### Requirement: Comparable evidence
Each slice SHALL include before and after database callback counts and an independent security review.

#### Scenario: Matched journeys
- **GIVEN** equivalent disposable fixtures and restricted runtime credentials
- **WHEN** comparing the candidate with its base
- **THEN** the evidence separates document, dependent request and first interaction costs, identifies derived totals and includes sample sizes, failed callback counts and limitations
