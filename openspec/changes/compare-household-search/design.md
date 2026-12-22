# Design

## Context

At `7763393ca`, [global_search.rs](../../../src/models/care/global_search.rs) reads all household names and locations. It needs person names for treatments and location names for medicine subtitles even when those names do not match. [Treatment sources](../../../src/models/care/global_search/sources.rs) fetch all matching assignments and schedules and sort each in Rust. The callback counts in the proposal cannot tell us how many rows PostgreSQL visits or how long a connection stays busy.

## Goals / Non-Goals

Reduce work per completed search and per typing sequence while preserving disclosure and relevance. Compare both options inside PostgreSQL 18. Keep commands, translated presentation, links and the final merge in Rust. Keep clinical writes, audit events, search error recovery and the public response shape unchanged. No real patient data or production experiments.

## Decisions

### Separate efficiency from relevance

Freeze two reference result sets on synthetic fixtures.

1. Compatibility follows today's per-source first twelve. People and medicines use name order, locations use ID, treatments use folded raw medicine then person name. Preserve the full set of matching person IDs for treatment eligibility. Score the selected records and permitted commands, discard zero scores and return twelve overall.
2. A diagnostic reference scores every eligible match before truncation. For example, twelve earlier locations containing “pen” can hide a later location named “Pen”. Report exact matches lost, top-twelve overlap and first relevant position against labelled cases. Changing that outcome needs explicit agreement before adopting a different order.

Retain title scores of 100 for exact, 80 for prefix, 60 for substring and 40 for secondary matches. Break ties by command, person, medicine, assignment, schedule and location, then lowercased display title. Capture equal-key cases separately. A new stable ID tie-breaker needs approval if it changes visible order. Check Rust Unicode lowercase, PostgreSQL collation and literal pattern escaping against each other.

### A. Query live tables first

Use typed SeaORM predicates, scoped joins and subqueries in the existing tenant transaction. Move candidate selection to PostgreSQL one source at a time. Start with people and locations. Join all eligible participants to treatments and fetch display names only for selected rows. Keep medicine fields separate, including friendly name, category, barcode and dm+d code. Use a raw medicine name OR participant name predicate so medicine-only hits survive. Keep the current second-stage scoring on localized text.

Check [existing indexes](../../../migration/src/fresh/constraints.sql) under the restricted role before adding any. [PostgreSQL trigrams](https://www.postgresql.org/docs/18/pgtrgm.html) can accelerate literal infix patterns, but a pattern without usable trigrams can scan the whole index. Compare tenant filtering for two-character and punctuation queries. Check friendly-name index coverage on upgraded installations. [Full-text search](https://www.postgresql.org/docs/18/textsearch-controls.html) parses words and normalizes tokens, so replacing substring predicates with it risks losing partial names and codes. Exclude stemming, similarity cutoffs and typo correction from this comparison.

Verify typed support for escaping, ordering, aliases, joins and limits before prototyping. If parity fails, retain that source in Rust and record the cost. Any proposed SQL exception needs the exact unsupported operation, APIs checked, parameterization and separate review.

### B. Dedicated candidate table

Test this only if live queries leave a measured bottleneck that a projection could remove. Use a regular table keyed by household, source kind and typed source ID, with source version and the minimum matching fields. Validate kind-specific references. Prefer references for shared people and related medicines to avoid copying a rename to every treatment. Measure the joins this leaves. Exclude rendered text, permissions, commands, historical terms and query logs.

- Apply forced [row security](https://www.postgresql.org/docs/18/ddl-rowsecurity.html), least privilege and restricted non-owner tests. A tenant predicate alone cannot protect member-specific terms. Reject a design that makes otherwise hidden terms directly readable or widens writer privileges.
- Join candidates to current scoped sources, rematch live values and eliminate invalid or duplicate references before source ordering and limits. Missing candidates cannot be repaired by rechecking returned IDs alone.
- Maintain source and projection atomically across every writer, including imports, jobs, rename, relink, retirement, deletion and household removal. Preserve existing lock order and clinical audit behavior. Never grant a household writer cross-household access to propagate a shared rename.
- Start dual maintenance before backfill. Drain older web, worker and import processes or prove their writes are covered atomically. Invalidate readiness before restoring any older writer. Reconcile by household with version checks and deletion protection so replay cannot resurrect old terms. Verify completeness against live sources under concurrent writes before enabling reads. Incomplete or uncertain generations use A within normal authorization. An access denial never triggers fallback.
- Reject periodic materialized refresh or asynchronous indexing for this trial because new matches could be absent between refreshes. Reject the projection if completeness or safe maintenance cannot be proved.

### Common disclosure path

Reuse BrowserPage, TenantTransaction, household_people, medication_scope including member-created unlinked medicines, and live command permissions. Preserve session, household selection, approval, suspension, guardian and management checks. Retain disclosure::results and final actor checks with existing locks, exact assignment or schedule ID, person, medicine, updated_at and lifecycle state. Preserve HTML portrait consent and platform checks. Keep no-store behavior. Collect aggregate metrics without search text, result labels, identifiers or raw production plans.

## Risks / Trade-offs

### Evidence and selection

Use the same pinned build profile, configuration, statistics, restricted role and generated data across revisions. Repeat the existing 0/1/6/15 fixtures. Add 100, 1,000 and 10,000 linked treatments, varying person and location counts independently, a heavily shared medicine, many unrelated tenants and many invisible matches. Compare manager and member paths. Include misses, common and rare terms, two-character patterns, identifiers and rapid typing with cancellations.

Record whole-request callbacks separately from statements, rows visited and transferred, bytes, buffers, spill, database CPU and time, pool occupancy and lock waits. Inspect representative analyzed plans with buffers. Measure completed searches per second at equal concurrency and error rate, including cancelled work. Record storage, WAL, maintenance fan-out, write p95 and rebuild duration for B and any added indexes.

Defer timed runs until the database sweep is complete, other threads have finished and the Mac and Docker are quiet. Use serial disposable fixed-limit environments, record host load, warm each revision and interleave matched batches. Stop on pressure. Report sample sizes, p50/p95, absolute and percentage deltas for server time and browser time from last keystroke through visible results, including debounce. Repeat noisy runs. Keep the release-wide capacity run separate against the pinned current release.

| Evidence | Decision |
| --- | --- |
| A reduces transfer and database work without a material regression | Prefer A and stop if it meets the agreed capacity target |
| A misses the target and plans show repeated joins or sorts dominate | Trial B against A with the same correctness and write workload |
| B clears the agreed incremental capacity and write-cost gates and passes recovery tests | Seek approval for B |
| Evidence is noisy, access differs or costs exceed the agreed limits | Keep the last verified path |

### Open decisions and rollback

Before trials, agree on target household sizes, read/write mix, minimum worthwhile capacity gain and maximum write and storage overhead. Keep compatibility unless a separate relevance change is approved. Record a reason for skipping B if A suffices.

Roll out only after independent Astra review and a separate decision. Retain the previous read path through verification. Disable projection reads first on divergence, reconcile under restricted maintenance access and verify rollback before retiring any table or index. Test fresh installation and upgrade from a published release with the restricted schema-update login.
