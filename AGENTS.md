# MedTracker Rust agent guide

Read and apply these repository skills before Rust work:

- [.agents/skills/rust-loco-architecture/SKILL.md](.agents/skills/rust-loco-architecture/SKILL.md)
- [.agents/skills/rust-tooling/SKILL.md](.agents/skills/rust-tooling/SKILL.md)
- [.agents/skills/rust-drift-audit/SKILL.md](.agents/skills/rust-drift-audit/SKILL.md)

For signed-in reads, writes, browser interactions and shared page loaders, apply
[medtracker-performance](.agents/skills/medtracker-performance/SKILL.md).
Follow the [page performance guide](docs/development/page-performance.md)
for full-request budgets, fixture growth and evidence before adoption.
For new or changed interactions, test through the usable result. Include
redirects, document navigations, fragment bytes and streamed database work
where relevant. Explain and independently review any increase in a limit.

Read the global `start` skill before new work. Discover and call Serena initial
instructions before broad exploration; if unavailable, state that and use direct
repository tools. Use Context7 for current dependency/API details when available.

Loco 1.4 is the root application (`src/`, `migration/`, `config/`, `assets/`).
Views use Tera and DaisyUI. PostgreSQL 18 is the minimum. The Rails application and
the earlier Axum port are archived in git history. Rust is fresh: no Rails data
import, credential migration, schema parity or reverse migration. Never reset or
silently adopt an existing populated database. No production deployment is
authorised.

Read [the accepted decisions](docs/design.md#accepted-rust-direction). Architecture
acceptance is not proof of implemented behaviour. Preserve API/MCP contracts except
explicitly superseded access/location semantics; update OpenAPI, clients and ADRs
together for deliberate changes.

See [MedTracker choices beyond stock Loco](docs/design.md#medtracker-choices-beyond-stock-loco)
before changing domain jobs, identity, browser middleware, migrations or test setup.

Use Fish syntax and prefix commands with RTK. Use `task` entry points; run
`task ci` for application changes. For docs run `task docs:build` and
`git diff --check`; tooling changes need their focused tests. Write and observe
a failing test before behaviour changes, then make it pass and refactor.
Do not change comments except for requested documentation/guardrails or lint fixes.
Do not introduce broad lint suppressions, including tests and generated entities.
Use `jq` for JSON inspection. Fixture passwords are `password`.

New migrations must pass an upgrade from a published previous release tag using
the restricted schema-update login. Administrator-backed fresh installs do not
prove upgrades work. Run `task image:test:upgrade PREVIOUS_IMAGE=<image>`; the
release-image workflow checks this on both architectures before publication.

## No Python

Do not write or use Python for repository implementation, setup, build orchestration,
helpers, code generation, validation or tests. This includes temporary scripts and
one-off commands, not just committed files. Use native tool commands, Task/Compose,
Fish, or the existing Rust/JavaScript test facilities. Replace existing Python
helpers when changing the workflow they serve; do not extend them or introduce
another scripting framework to replace them.

## Local Rust verification

Preserve other worktrees and unrelated changes. When checkouts share a Cargo
build directory, isolate both build intermediates and targets per worktree
as shown in [.agents/skills/rust-tooling/SKILL.md](.agents/skills/rust-tooling/SKILL.md).
If failing test names are absent from this checkout, verify which sources
produced the binaries before changing application code.

Run the repository Task entries directly from your checkout:

```fish
rtk task ci
rtk task test:integration TARGET=care_api FILTER=fixture
rtk task test:browser
```

Integration and browser tasks provision disposable PostgreSQL (and RustFS
where the suite needs it) through `compose.yaml`; they do not require a
pre-existing database. When `MEDTRACKER_OWNED_DATABASE=1` and `DATABASE_URL`
are already set, the same tasks reuse that instance instead of provisioning.

## Application and delivery rules

Runtime settings come through `ctx.config.settings`, never `std::env` in `src/`.
Declare variables via `get_env` in `config/*.yaml`; preserve absent/null fallback
to stored settings. Use full `App::boot` Loco TestServer acceptance with restricted
runtime credentials and ConnectInfo where needed. API tests share one run-owned,
pre-migrated PostgreSQL database prepared by native nextest setup; use generated
scenario IDs and tenant-scoped assertions. Reserve all nextest workers for true
global schema, role, catalogue or queue tests. Privileged reset stays in the test
harness. Browser journeys retain template-cloned fixtures.
Retain socket-specific coverage, real RLS, email stub/outbox and audit assertions.
Never enable global truncation or use administrator credentials at runtime.

Use SeaORM entities, relations, expressions and query builders for database access,
including joins, filtering, pagination, aggregation and locking. Raw SQL strings,
custom SQL fragments and direct driver/backend-specific APIs (for example SQLx
PostgreSQL pools, rows or query adaptors, or hard-coded PostgreSQL query builders)
are prohibited when SeaORM can express the required behaviour. Do not bypass
SeaORM for convenience, familiarity or an assumed performance benefit. This rule
also applies to migrations, fixtures and tests.

An exception is allowed only when SeaORM cannot provide the required functionality.
Before using one, identify the exact unsupported operation and the SeaORM APIs
checked; document that limitation and the narrow exception in the code and PR.
Keep the exception isolated, parameterise all values, preserve tenant/RLS and
transaction boundaries, and cover the behaviour with focused acceptance tests.
Use the connection-provided backend when constructing statements; hard-code a
backend only when its specific functionality is the documented limitation.

Use published release versions for package dependencies, never Git SHA or unreleased
branch dependencies. Retain committed lockfiles and artifact integrity checksums.

Use maintained protocol and crypto libraries. Search dependencies before custom
security code; document an exact limitation and interoperability/negative tests
if custom work is unavoidable. Better Auth is not proved faulty. Keep live
permission checks, RLS, replay protection, atomic stock deduction and mail outbox.

## Web UI design and review

Before designing, changing, auditing or reviewing web templates, components,
styles or interactions, read and apply
[medtracker-ui](.agents/skills/medtracker-ui/SKILL.md) and the
[UI guide](docs/ui.md). Use native DaisyUI components and documented
variants. Existing markup and CSS alone do not establish precedent.
Respect recorded decisions within their scope. Ask before establishing a
new reusable convention. Investigate upstream first and obtain explicit
approval before implementing a new departure. Block clear new violations
in review. Address existing deviations in focused stages.

Run `task ui:lint` before and after UI changes. Review new warnings and
verify the affected journey. Follow the [warning policy](docs/ui.md#warning-mode)
when a tool misreads Tera or a recorded exception applies.

- Inspect the signed-in view before proposing changes. Check what is already
  visible on desktop and mobile before adding labels or controls.
- Read [the glossary](docs/glossary.md) before introducing domain terms.
- Compare actions with the equivalent signed-in screen on current main before
  adding buttons. Check rendered size, shape and focus at both viewport sizes.
  Shared layout selectors can override component styles.
- Follow the [action conventions](docs/ui.md#choose-actions) across the app.
  In weight tracking, Weight history and Correct reading both use soft primary.
- Identify the affected record in delete confirmations. Check keyboard
  cancellation and focus return to the button that opened the dialog.
- Give each card at most one prominent primary action. Make status labels
  visually distinct from controls. Use text alongside colour and show
  proportions only when the scale is meaningful.
- Check where each action leads. Prefer direct links to single-item menus
  and remove redundant controls before restyling them. Check fixed trays
  for duplicate actions.
- Verify visual-only changes by inspecting the rendered UI. Do not add tests
  solely to assert colours, CSS classes, spacing or other styling choices.
  Remove temporary styling assertions before handoff. Keep tests for behaviour
  and accessibility, including focus and contrast.
- Test keyboard use and distinguish repeated controls by accessible name.
  Review desktop and mobile screenshots in light and dark themes for
  hierarchy, consistency, alignment, spacing, clipping and repetition.
  Keep relevant evidence and exclude unrelated generated captures.
- For substantial UI changes, have an independent reviewer inspect the
  screenshots and behaviour before requesting human review. Check whether
  each control is needed, the primary action is obvious, equivalent controls
  behave consistently and the interface is accessible and ready to publish.

Verify visible UI through the browser at desktop/mobile sizes with screenshots
under `docs/screenshots/`. Keep keyboard access, labels, errors, focus, contrast
and dialog handling accessible. Never put queries in template loops.

## GitHub Actions

Follow the [workflow development rules](docs/development/ci.md#workflow-development).
Use native GitHub Actions path filters where possible. Never use a Node script
to select workflow paths.

## Delivery

Use Conventional Commits. Before every commit verify author, committer and signing
identity. If 1Password cannot sign, disable signing for that commit only. Preserve
external worktrees. Publication belongs to the delivery controller; do not merge,
deploy or act on live data. Report local, published, accepted and deployed states
separately. Lefthook recreation is delivery Task 4, not a Task 1 success claim.

Use Sol for implementation and routine review. Reserve Astra for security reviews.
Publish completed, independently verified slices as separate PRs against main;
do not hold finished guidance or tooling behind the application refactor.
