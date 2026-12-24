# Health navigation

## Purpose
Keep people oriented while they browse or record a household member’s health information.

## ADDED Requirements

### Requirement: Personal entry
Health SHALL open the viewer’s accessible record independently of other sections.

#### Scenario: Another person is selected on Dashboard
- **GIVEN** a member viewing another person or All Family
- **WHEN** they open Health from global navigation
- **THEN** they see their own overview without a chooser

#### Scenario: No accessible personal record
- **GIVEN** a member without a visible personal record
- **WHEN** they enter Health
- **THEN** only authorised choices or the empty state appear

### Requirement: Switch person
The overview SHALL offer individual authorised people with keyboard support and URL-backed selection.

#### Scenario: Switch and return
- **GIVEN** two visible people
- **WHEN** the viewer switches to the second and uses Back
- **THEN** the first person and their actions return together

#### Scenario: Invalid selection
- **GIVEN** a foreign or revoked person
- **WHEN** the viewer follows their direct link
- **THEN** no personal details are disclosed or substituted

#### Scenario: Direct link, refresh and Forward
- **GIVEN** a viewer opens a permitted person URL
- **WHEN** they switch with JavaScript and use Back, Forward or refresh
- **THEN** switching requires zero document navigations and the URL always identifies the displayed person
- **AND** late responses cannot replace the current selection

### Requirement: Consistent ancestry
Health pages SHALL preserve the selected subject and offer a path back to their overview.

#### Scenario: Navigate from a recent event
- **GIVEN** an overview with a recent event
- **WHEN** the viewer opens it
- **THEN** Episode details offers Health and All health events for that person

#### Scenario: Shared destinations
- **GIVEN** a viewer navigating from Health
- **WHEN** they visit Conditions or a measurement report
- **THEN** the trail returns through Health for that person

#### Scenario: Breadcrumb inventory
- **GIVEN** the selected person is visible
- **WHEN** the viewer follows any of these journeys
- **THEN** each earlier item links to the named page for the same person

| Root | Descendants in order |
| --- | --- |
| Health | All health events → Episode details → Edit update |
| Health | All health events → Record illness or suspected side effect |
| Health | All health events → Episode details → Edit episode |
| Health | Conditions → Condition details → Edit condition |
| Health | Conditions → Add condition |
| Health | Measurements → Individual history → Measurement report |
| Health | Measurements → Record measurement |
| Health | Weight trends → Weight history, including date ranges |
| Health | Weight trends → Record weight |
| Health | Referrals → Past referrals |
| Health | Referrals → Referral history → Update referral |
| Health | Referrals → Add referral |

#### Scenario: Report origin
- **GIVEN** a viewer opens a report from a measurement history
- **WHEN** they return via its breadcrumb
- **THEN** the same measurement and selected dates are restored
- **AND** independently opened reports retain Reports as their parent

#### Scenario: Event return
- **GIVEN** a viewer opens details from a filtered event list
- **WHEN** they return to that list
- **THEN** the status, kind, condition and originating event position are restored when returning through browser history
- **AND** private free-text search clears on leaving the list and never enters the URL or stored history

### Requirement: Record in context
Weight, illness and suspected side effect creation SHALL support accessible dialogs and full-page fallback.

#### Scenario: Cancel or correct
- **GIVEN** an authorised viewer opening a recording dialog
- **WHEN** validation fails
- **THEN** the draft remains editable and cancellation restores focus without a write

#### Scenario: Save
- **GIVEN** a valid draft
- **WHEN** the viewer saves
- **THEN** the originating view refreshes with the saved result, zero enhanced document navigations and no duplicate write

#### Scenario: Access withdrawn
- **GIVEN** the person is no longer writable
- **WHEN** a draft is submitted
- **THEN** the operation fails safely without committing clinical changes
