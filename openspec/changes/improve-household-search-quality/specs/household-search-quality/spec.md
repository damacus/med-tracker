# Spec Delta

## Purpose

Evaluate whether signed-in household search helps each user find the intended authorized record, and protect that behavior as search changes.

## ADDED Requirements

### Requirement: Reproduce a representative population

The evaluation MUST separate dataset size, household visibility, journey frequency and request concurrency.

#### Scenario: Recreate a signed-in population

- **GIVEN** a frozen manifest for 1,000 synthetic users
- **WHEN** either revision is seeded into a fresh disposable database
- **THEN** each user has ten distinct household medications assigned to their person and the population has exactly 10,000 medication records and 10,000 active assignments
- **AND** household roles, person grants, visibility and logical record identities match the manifest across both runs

#### Scenario: Replay ordinary activity

- **GIVEN** the central daily model of 2,000 journeys and a busiest hour containing 400 starts
- **WHEN** the same seeded hour runs on each revision
- **THEN** arrivals are staggered across active users and the report distinguishes starts, completions, requests, cancellations and retries
- **AND** light, heavy and short burst scenarios are reported separately

### Requirement: Judge relevance independently of the implementation

The benchmark MUST use frozen expected destinations from explicit intents and authorized fixture relationships. It MUST distinguish unambiguous, ambiguous, negative and unavailable results.

#### Scenario: A result appears after the first twelve candidates

- **GIVEN** twelve earlier partial matches and a later unique exact medicine name
- **WHEN** the user searches for that exact name
- **THEN** the expected first result is the authorized medicine regardless of insertion order
- **AND** the evaluator records whether a failure occurred during retrieval, scoring or presentation

#### Scenario: Ambiguous names

- **GIVEN** several authorized formulations or people with the same display name
- **WHEN** the query does not uniquely identify one record
- **THEN** the evaluation scores the acceptable set and distinguishability separately from unique first-result accuracy
- **AND** no result is credited solely because it shares a label with the intended record

#### Scenario: Negative and failed searches

- **GIVEN** a confirmed no-match input and a separate simulated search failure
- **WHEN** the evaluator observes the two journeys
- **THEN** unrelated record suggestions count as false positives for the negative input
- **AND** the failure is reported separately and never credited as a correct empty answer

### Requirement: Protect exact matches and distinct records

Improved search MUST prioritize unique permitted exact medication identifiers and names over partial record matches while preserving identity, meaningful numeric distinctions and explicitly selected destinations.

#### Scenario: Exact identifier versus a partial match

- **GIVEN** one accessible exact identifier with leading zeros and several records containing part of that code
- **WHEN** the complete identifier is supplied
- **THEN** the exact record ranks first and the identifier is compared without numeric coercion
- **AND** a nearby code is never promoted as a fuzzy identifier match

#### Scenario: Explicit strength or person

- **GIVEN** similarly named records with different recorded strengths or owners
- **WHEN** the labelled query uniquely identifies one by its recorded text
- **THEN** a record with a conflicting strength or person cannot satisfy the intent
- **AND** normalization cannot silently change a decimal, unit, formulation or destination

#### Scenario: The user selects a suggestion

- **GIVEN** a mixture of commands and records across result types
- **WHEN** the user views the suggestions and selects a result by keyboard or pointer
- **THEN** the benchmark verifies the visible first result, focus order and exact selected route against the intent
- **AND** search performs no automatic treatment or stock action

### Requirement: Maintain current access through disclosure

Search MUST exclude unauthorized candidates before selection and retain live disclosure checks. The evaluation MUST enforce this independently of aggregate relevance.

#### Scenario: Foreign and hidden matches

- **GIVEN** a member with visible unlinked stock they created and more than twelve better text matches hidden by permissions or another household
- **WHEN** the member searches
- **THEN** adding those hidden records leaves visible order and counts unchanged and cannot displace the permitted result or disclose hidden titles, counts, links or snippets
- **AND** their presence cannot improve the quality score

#### Scenario: Authorization changes during a request

- **GIVEN** an admitted signed-in request with a pending treatment result
- **WHEN** the session expires, consent is withdrawn, membership is suspended or the exact treatment is retired or relinked before disclosure
- **THEN** the existing denial and withholding rules apply and no invalid data reaches the client
- **AND** any disclosure fails the candidate regardless of its other scores

#### Scenario: Repeated reads and rolled-back writes

- **GIVEN** repeated searches and a rename or reassignment that rolls back
- **WHEN** the authorized user searches again
- **THEN** the rolled-back change is absent and search has introduced no clinical side effects
- **AND** existing audit behavior is preserved and benchmark output contains no private query or result text

### Requirement: Compare quality and resource cost before adoption

Each proposed change MUST have a paired comparison against the original on the same labelled cases and workload. Acceptance criteria MUST be recorded before evaluation.

#### Scenario: Decide whether to retain a change

- **GIVEN** a pinned baseline and a candidate evaluated with the same fixture, restricted role, arrival trace, build profile and browser conditions
- **WHEN** results are summarized
- **THEN** the report includes denominators, first-result accuracy, top-three success, reciprocal rank, recall at twelve, false positives, critical failures, per-family changes and uncertainty
- **AND** it includes measured browser and server p50 and p95, database work per journey, errors, cancellations and sample sizes
- **AND** a failed safety gate or insufficient evidence prevents adoption
