# Design

## Context

Pin the original implementation at `7763393ca` as the reference. Record the current main SHA before implementation. If main has advanced, compare each candidate with its unmodified parent and also report the cumulative change from the frozen original on the same compatible harness. Keep unrelated drift separate. [The selector](../../../src/models/care/global_search.rs) scores exact titles, prefixes, substrings and secondary text at 100, 80, 60 and 40. It admits records from two characters and returns at most twelve results. People and medicines can be cut off in name order, locations by ID and [treatments](../../../src/models/care/global_search/sources.rs) by medicine and person before final ranking. Barcode and dm+d fields share the secondary score. Commands, people, medicines, assignments, schedules and locations compete for the same slots.

The browser fetches commands on opening, waits 150 ms after input, cancels superseded searches and groups suggestions by type. Compare the server result list, HTML links, visible suggestions, keyboard order and selected destination. Preserve blank HTML, blank JSON commands, one-character commands, localization, no-store, invalid input, HEAD and retry behavior.

## Goals / Non-Goals

Make the intended authorized record easier to find on the first attempt. Make a wrong first choice and a missing result visible separately. Keep database demand and user-perceived delay within predeclared limits. Keep current search architecture and request boundaries. No broad retrieval of clinical text, external service, new persistent index or change to stock, dosing, audit or existing client contracts.

## Decisions

### Build one representative population

Generate an immutable seed manifest with a fixed clock, locale distribution and versioned synthetic identifiers. Count every login once. Use 600 single-user households, 150 two-user households and 25 four-user households. That gives 775 households and 1,000 distinct signed-in users. Assign each person ten distinct household medication records with one active assignment each, for exactly 10,000 medication records and 10,000 assignments. Vary schedules, strengths, forms, locations and recorded aliases without duplicating stock. Model owner, administrator and member roles separately from view, record and manage grants. Include household governance without a grant to another person. Freeze an independently reviewed visibility matrix for each actor and result kind using the [glossary](../../../docs/glossary.md) and accepted access policy. Compare twin fixtures differing only in hidden matches. Visible order and count must be identical. Ten assigned medicines need not mean ten visible results.

Repeat names and partial codes across households. Include near-identical labels, different strengths, names shared by relatives and unambiguous codes with leading zeros. Verify counts and actual scoped visibility before every run. Keep special cases such as more than twelve hidden items, unlinked creator-visible stock, revoked membership and tied cutoffs in separately reported fixtures. Never pad the representative population to manufacture failures.

### Establish independent expected results

Freeze a machine-readable case manifest before testing. Each case records a synthetic actor key, household, locale, typed input sequence, intent, acceptable first destinations, all relevant typed destinations, forbidden results and expected empty, ambiguous or failure state. Resolve stable fixture keys to generated IDs at runtime. Use the record kind and exact destination, including treatment fragments. A medicine, its assignment and a relative's similarly named item are distinct.

Create at least 20 labelled intents per user, including successful, ambiguous and negative queries. Split whole households into development, validation and sealed test groups near 60/20/20 by user count. Stratify roles, household sizes and locales. Keep spelling variants and generated alias families together within a split. Include at least 100 held-out cases per primary query family and report underrepresented intersections separately. Keep an additional unseen name family for generalization checks. Derive labels from the fixture relationships and explicit user goals, independently of search output. Have a second Astra reviewer adjudicate a stratified sample and every ambiguous or safety-sensitive case before freezing labels. Exclude disputed cases from tuning, record exclusions and resolve them before release.

| Family | What to judge |
| --- | --- |
| Exact identifiers | Complete barcode and dm+d code, leading zeros, repeated codes and one-digit near misses |
| Medication names | Recorded display and raw names, friendly aliases, prefix, infix, mixed case and two-character input |
| Formatting | Spaces, punctuation, accents, non-ASCII case, literal percent, underscore and backslash, equivalent spacing within an explicitly recorded strength |
| Mistakes | Single insertion, deletion, substitution and transposition, plus genuine no-match strings and similar valid names |
| Ambiguity | Different strengths, units, formulations and people with the same label, including a correct result after twelve earlier partial matches |
| Other destinations | Person, location, assignment, active schedule, localized command and cross-kind collisions |

Keep one unambiguous target when the task specifies a particular user record. For ambiguous tasks label a set of acceptable destinations, judge whether alternatives can be distinguished and never reward an arbitrary tie as a unique answer. For a deliberately broad query with more than twelve relevant records report the maximum possible recall and the actual fraction separately. Label known negatives explicitly. A server error or cancelled request is never a correct empty answer.

### Measure quality first

Run the development and validation cases through signed-in HTML and JSON with restricted credentials on the original before tuning. Lock the winning candidate before exposing any sealed baseline or candidate scores. Then run both across the entire corpus. Run desktop and mobile browsers on fixed development and validation samples, then at least 300 held-out intents per viewport plus all critical cases. Predeclare visible first-result accuracy for the target family as primary, equally weighting desktop and mobile and counting each household as a cluster. Check default Enter, HTML and JSON independently for regressions. Compare visible order, default Enter destination and arrow-key selection. Record the first prefix that surfaces the target, number of keystrokes and scripted completion rate. Report simulated behavior separately from actual user satisfaction.

| Measure | Definition |
| --- | --- |
| First-result accuracy | Unambiguous positive intents with the intended destination first divided by all such intents, counting errors and misses as failures |
| Top-three success and reciprocal rank | Fraction with an acceptable target in positions 1–3 and mean reciprocal position of the first acceptable target, with zero for missing targets |
| Recall at twelve | Per positive query, distinct relevant destinations returned divided by all labelled relevant destinations. Also report coverage adjusted for the twelve-place ceiling |
| False positives and misses | Fraction of confirmed negative intents returning any record, and fraction of positives with no relevant result. Count unrelated commands separately |
| Critical errors | Wrong unique identifier, wrong person or explicitly conflicting strength first, forbidden disclosure, stale link and misleading automatic selection, with raw counts and denominators |

Report unweighted per-family results, equal-user averages and a separately weighted usage estimate. Report by role, locale and household size. Use paired changes in percentage points and household-clustered 95% bootstrap intervals. Show gained, lost and unchanged cases. Keep the sealed test set for the selected candidate and baseline only. Repeated reads of one label add no independent accuracy evidence. Refresh the sealed set before tuning against a failed release evaluation.

### Model everyday usage

These are initial synthetic assumptions, not observed customer traffic. Use a fixed seeded schedule with independent arrival times across users. For the central scenario assume two search starts per registered user per day on average, including inactive users, with 20% in the busiest hour. Also evaluate a light day and the earlier ten-search illustration. Vary activity by user and spread activity across the day. For example, the central day can have 400 inactive users, 400 making two searches and 200 making six.

| Scenario | Journeys/day | Starts in busiest hour | Mean starts/s in that hour |
| --- | ---: | ---: | ---: |
| Light, 0.5 per user | 500 | 100 | 0.028 |
| Central, 2 per user | 2,000 | 400 | 0.111 |
| Heavy, 10 per user | 10,000 | 2,000 | 0.556 |

Sample active users across households. Start with 50% name or partial name, 15% recorded alias, 10% identifier, 10% misspelling or formatting, 10% person or treatment and 5% location or command. A journey starts when search opens. Give it exactly one outcome — intended destination reached, wrong destination, terminal empty response, abandonment, or failure. Include all outcomes in the scheduled totals. Superseded fetches remain part of the same journey. Predeclare abandonment and typing distributions with the seed. Freeze the split and vary it in sensitivity runs. Confirm assumptions with aggregate, privacy-safe counters if available. Never collect real input or result text.

Replay fast typing, pauses beyond debounce, backspacing, pasting, cancellation and selection with realistic think time. Calibrate the HTTP replay against actual browser traces including open, labels, requests cancelled after dispatch and any retries. Count actual requests and completed journeys independently. At four requests per central journey the illustration is 0.44 requests/s in the busiest hour. Replace that multiplier with measured fan-out. Add a separate burst of ten distinct users starting within five seconds. Never synchronize the whole population.

Replay a full central busy hour per revision and at least three matched ten-minute windows for light and heavy demand at their original rates. Repeat the burst ten times with different actors. Within the 400 central starts, use at least 100 browser journeys per viewport scheduled in place of HTTP replay, including the normal query mix. Time final input through the first animation frame with the expected rendered state. Record timeouts at the 15-second client deadline and count them as failures. Report planned abandons separately, use all starts for success rates and repeat whole hours until each viewport has at least 100 terminal measurements per revision. Warm each build first, alternate run order and repeat noisy or disrupted windows. Extend sparse scenarios before interpreting p95. Keep bulk corpus evaluation outside timings. Record offered and achieved rates, unavailable and abandoned journeys, and work that finishes after cancellation.

### Improve in separate slices

1. Diagnose retrieval loss versus ranking loss with an exhaustive authorized fixture reference. Reproduce a late exact name and a complete code outranked by a partial match. Correct loss before source cutoffs, then prioritize unique exact identifiers and exact recorded names. Preserve explicit command intent and tie behavior unless independently approved.
2. Test conservative name and spacing normalization against recorded fields. Preserve numeric identifiers, decimal values, strengths, units and formulation distinctions. Do not infer brand equivalence or recommend substitutions. Confirm that browser grouping and Enter follow the intended destination.
3. Only if labelled misses remain, trial opt-in typo suggestions for names behind a separate decision. Keep literal matches ahead, require reviewed confidence and ambiguity rules, and exclude fuzzy identifiers, strengths and automatic medication actions. Reject broadening that increases critical errors.

Use SeaORM and existing tenant transactions. Keep authorization before selection and final actor, roster, consent, medication and exact treatment checks before disclosure. Recheck membership suspension, reassignment and retirement while a request is in flight. Keep audit and rollback behavior intact. Do not log sensitive text, identifiers, URLs or response bodies. Use synthetic case keys in restricted artifacts and publish aggregates only.

## Risks / Trade-offs

### Proposed acceptance criteria

Agree and freeze these proposals before seeing candidate results. A candidate must improve the targeted held-out family by at least two percentage points in first-result accuracy or remove a predeclared reproducible critical failure. Require a positive lower 95% confidence bound for an ordinary improvement. Report exact fixes as case-level evidence when too sparse for a statistical claim. Require zero unauthorized disclosures, zero wrong unique identifier first results, zero conflicting explicit strength or person first results, and no new critical errors. Require no regression in overall first-result accuracy or recall at twelve on each surface, no drop in default Enter accuracy, no higher negative false-positive rate and review every newly lost case. Reject unexplained decreases in any role or locale.

Propose p95 visible suggestions within 300 ms of final input including debounce under central demand. Require no more than 10% regression in matched p95 latency, database CPU per completed journey or callbacks per completed journey. Report total database CPU and calls across the window including failed, cancelled and abandoned work divided by both starts and completions. Keep background, fixture and warmup measurements separate. Preserve existing per-route regression budgets. Re-measure uncertain differences and reject candidates that increase errors or exhaust the connection pool. A lower callback count alone cannot justify poorer results.

If no candidate clears the gates, retain the original behavior and publish the measured gaps. Synthetic workload weights, clinical label review, any synonym source and fuzzy suggestion UX remain open decisions. No implicit production rollout.
