---
name: rust-page-performance
description: Measure or review MedTracker signed-in interactions, query budgets, shared loaders and database growth as fixtures expand. Use for changes to authenticated GETs, saves, streams, fragments or navigation. Skip purely visual changes and unrelated background jobs.
---

# Signed-in page performance

Read AGENTS.md, docs/adrs/0031-authenticated-page-reads.md and docs/adrs/0032-page-performance-evidence.md. Use docs/development/page-performance.md for diagnostics and the PR evidence template.

- Identify the exact route, role, representation and effects. Trace middleware, layout and model together. Check the route inventory in openspec/changes/coordinate-authenticated-page-reads/inventory.md against current code.
- Start with the existing full-boot test in tests/care_api. Compare small and larger fixtures and observe the failure first. Require expected content, zero failed callbacks and the named budget. Aim for 25 calls on representative reads. Retain tighter limits and documented exceptions. Flag growth or an unexplained budget increase even if timings improve.
- Batch typed SeaORM reads for visible records. Keep RLS, locks, post-wait revalidation and final subject-specific checks. Verify denial and harmless concurrent edits. Follow actions and check rollback. Review shared callers before changing a projection.
- Run focused acceptance tests and full CI for application changes using the configured verification workflow. Request independent security review for adoption. Report the exact source, evidence, exceptions and remaining work.
- Distinguish callbacks, PostgreSQL commands, elapsed time and verified capacity. Never infer one from another. Respect the current rollout's timing deferral. Do not launch a competing load test during review.
- Budget each changed interaction through the usable result. Include redirects and document reloads. For enhanced saves use tests/support/interaction.rs with Playwright. Check fragment size and content. For streams count callbacks through body completion as in tests/care_api/dose_write_budget.rs.
- Compare before and after on matched disposable fixtures. Record any exception and obtain independent review before raising a ceiling. Preserve fallback navigation and never skip a live check to meet a budget.
