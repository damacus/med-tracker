# Tasks

## 1. Freeze the evaluation before changing search

- [x] 1.1 Record the original and comparison SHAs, fixture seed, clock, locales, role and grant distribution, query weights, typing and abandonment model, primary measure and acceptance thresholds. Record any revisions to proposed assumptions before the baseline.
- [x] 1.2 Red. Prove the evaluator catches a wrong first destination, a correct title with the wrong link, duplicate credit, a late exact match, missing negatives, an error counted as empty, and a hidden result. Use hand-calculated expected metrics.
- [x] 1.3 Green. Build deterministic fixtures and assertions for 1,000 accounts, 775 households and exactly ten assigned household medicines per user. Verify scoped visibility on paired fixtures with and without hidden matches.
- [x] 1.4 Create at least 20,000 independent labelled tasks with the planned household split and critical-case coverage. Have Astra review labels independently. Freeze manifest checksums and seal the test split.
- [x] 1.5 Refactor reusable case loading, per-journey telemetry and aggregate reporting. Verify no private terms, paths, cookies or records enter diagnostics. Validate simulated typing against real browser request counts.

## 2. Capture the original results

- [x] 2.1 Run the unchanged search against development and validation sets. Separate retrieval loss, final ranking, browser grouping and keyboard destination errors. Save failure categories and sample sizes using [the comparison template](comparison.md).
- [ ] 2.2 Exercise blank, short, malformed, localized, failed and retried queries. Test grants, cross-household isolation, unlinked creator stock, revocation, consent, suspension, retirement, relinking, repeated reads and rollback under restricted credentials.
- [ ] 2.3 Record original workload results using the seeded central hour, light and heavy windows and staggered bursts. Include real desktop and mobile browser journeys. Confirm the host is quiet and discard disturbed comparisons.

## 3. Improve one behavior per candidate

- [x] 3.1 Red. Reproduce exact names lost to source cutoffs and unique codes buried below partial matches. Include leading zeros, duplicate identifiers, hidden matches and cross-kind collisions.
- [x] 3.2 Green. Correct the smallest demonstrated retrieval or ordering problem inside the existing architecture. Verify default Enter and selection order in addition to HTML and JSON.
- [x] 3.3 Refactor only after parity checks pass. Compare with the unchanged baseline and previous accepted slice on development and validation data. Record gained and lost cases and database cost.
- [x] 3.4 Repeat red, green and refactor separately for recorded aliases and conservative formatting when supported by measured misses. Reject any change that conflates people, strengths, forms or units.
- [x] 3.5 If unresolved spelling errors justify it, seek a separate decision on suggestion behavior, ambiguity thresholds and label review before trialling typo tolerance. Record why this step is taken or skipped.

## 4. Verify and decide

- [x] 4.1 For every slice use the queued launcher from Fish. Start with `rtk proxy node ~/.local/lib/medtracker-verification/slots.mjs test:integration TARGET=care_api FILTER=search_read`, then use the same launcher for focused unit tests and `test:browser FILTER=search`. Inspect desktop and mobile results when visible behavior changes.
- [ ] 4.2 Select and freeze a candidate using validation results only. Run original and candidate against the sealed cases, then repeat matched workload windows and compare with the original and same-base control. Keep the full-system scale test separate.
- [ ] 4.3 Fill every applicable comparison row with real measurements, uncertainty, sample counts and known limitations. Apply quality, access and performance gates separately. Document any rejection or inconclusive result.
- [ ] 4.4 Obtain independent Astra review of the diff, data separation, disclosure and before/after evidence. Resolve findings and rerun affected checks. Run full queued `ci` for application changes, `rtk task docs:build`, `rtk git diff --check` and `rtk proxy openspec validate improve-household-search-quality --strict`.
- [ ] 4.5 Publish only independently verified improvements with the original path available for rollback. Keep rollout and any expansion of search content separate.
