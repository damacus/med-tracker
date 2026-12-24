# GitHub Copilot Instructions for MedTracker

Follow root `AGENTS.md` and its three required local Rust skills. Loco 1.2,
Tera/DaisyUI and PostgreSQL 18 are primary. The Rails application is archived in git history.
Read ADRs 0013–0016 through `docs/design.md` for accepted fresh Rust decisions;
these supersede older parity, profile-table and per-person household grant assumptions.
No legacy data or credential migration is required. Do not claim planned household
behaviour already works. Use Task, Fish/RTK, TDD and the changed-area quality gates.

For web UI design, changes, audits and reviews, apply
`.agents/skills/medtracker-ui/SKILL.md` and `docs/ui.md`. Follow the web UI
rules in `AGENTS.md`. Block clear new violations and flag ambiguous cases
for review.
