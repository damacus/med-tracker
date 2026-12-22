# Spec Delta

## Purpose

Household search returns current, permitted commands and records in a predictable order while keeping private information within the active household.

## ADDED Requirements

### Requirement: Preserve search behavior across representations

Search MUST preserve current query handling, localized commands, typed destinations, result ordering and the twelve-result limit on both browser representations.

#### Scenario: Short queries

- **GIVEN** an admitted member with a limited command set
- **WHEN** the query is absent or blank
- **THEN** HTML shows no matches and JSON returns only available commands in definition order up to twelve
- **AND** a single nonblank character searches commands only

#### Scenario: Literal record matches

- **GIVEN** people, locations, medicines and treatments with mixed case, non-ASCII characters, punctuation and numeric codes
- **WHEN** a trimmed query contains at least two characters
- **THEN** percent, underscore and backslash match literally and each source retains its existing field selection
- **AND** localized titles, subtitles, links and order match the approved reference

#### Scenario: More than twelve matches

- **GIVEN** twelve earlier partial matches and a later exact match within one source
- **WHEN** the candidate implementation is compared with the current service
- **THEN** it preserves the approved source cutoffs and final ordering
- **AND** the comparison reports any missed exact match separately

### Requirement: Enforce live access throughout search

Search MUST restrict candidates before selection and recheck disclosure before responding. Search data MUST NOT grant access.

#### Scenario: Hidden results cannot displace permitted records

- **GIVEN** more than twelve matching records hidden from a member and a visible matching medicine created by that member without an assignment
- **WHEN** the member searches with another household containing matching names
- **THEN** the permitted medicine remains eligible and hidden or foreign records contribute no visible data or ranking positions

#### Scenario: Authority or treatment changes during a request

- **GIVEN** an admitted search with pending results
- **WHEN** access is revoked or a treatment is relinked, ended or retired before final disclosure
- **THEN** the response withholds invalid results according to the existing denial contract even if the person and medicine remain visible
- **AND** no alternative search path bypasses that decision

### Requirement: Keep derived candidates current and isolated

Any dedicated projection MUST preserve live source visibility, transaction rollback and complete results across retries and rebuilds.

#### Scenario: Restricted access to copied terms

- **GIVEN** a restricted runtime role with missing or wrong household context or insufficient member permissions
- **WHEN** the role reads derived search data directly
- **THEN** it cannot retrieve protected terms or references

#### Scenario: Rollback and replay

- **GIVEN** a source change that fails before commit and a later committed rename or deletion
- **WHEN** maintenance is retried and an older backfill batch runs twice
- **THEN** no rolled-back, duplicate or superseded match appears and newly committed matches remain available

#### Scenario: Incomplete rebuild

- **GIVEN** an incomplete generation during a shared-person rename
- **WHEN** an authorized user searches in either affected household
- **THEN** the live path provides current results under that household's existing authority until completeness is verified

### Requirement: Protect search failures and diagnostics

Search MUST preserve no-store responses and distinguish failure from a successful empty result without exposing private search data.

#### Scenario: Query failure

- **GIVEN** a signed-in user searching for a private term
- **WHEN** the search fails
- **THEN** the existing failure and retry behavior remains available
- **AND** new diagnostics omit terms, identifiers and result contents

### Requirement: Demonstrate scalability before replacement

A replacement MUST meet agreed capacity and write budgets with equivalent results and access checks.

#### Scenario: Growing household

- **GIVEN** matched restricted-role fixtures with increasing record counts
- **WHEN** the same search journey runs on each candidate
- **THEN** database calls do not grow per matching row and the standard fixtures stay within the recorded callback budgets
- **AND** adoption requires measured database work, throughput, latency and maintenance costs against the previous path
