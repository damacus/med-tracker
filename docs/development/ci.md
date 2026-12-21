# Required CI checks

Pull requests run `Classify Changes` and finish with `CI Success`. The main
ruleset requires `CI Success` and `Validate PR title`, rather than individual
conditional jobs or matrix shard names.

| Changed inputs | Mandatory validation |
| --- | --- |
| Loco application code, dependencies and runtime configuration | Formatting, Clippy, unit/integration/browser tests, dependency and security gates |
| Android implementation and build configuration | Android tests, lint, assemblies, release checks and pinned API drift |
| Published documentation and site configuration | Documentation build |
| Markdown and plans | Changed-file Markdown syntax and whitespace |
| Rust client tools | Formatting, compilation, Clippy and tests |
| OpenAPI and native generator inputs | Deterministic generation and Kotlin/Swift compilation |
| CI workflows | Workflow syntax validation |

The root OpenAPI contract also selects Android verification when the Android
application is present. Native applications use pinned contract copies.
An Android README alone runs Markdown validation. A plan inside `docs/` also
runs the site build because it is published documentation.

Lighthouse and mutation testing produce advisory reports. Their results and
duration do not block the required gate. Live canary tests, releases and
deployments are separate workflows.

## Routing and failures

`scripts/ci/policy.json` records path ownership and mandatory jobs. Changes to
the classifier, gate, policy or shared root tooling select every implemented
suite. Mixed changes select the union of affected suites. An unknown path
fails classification until its ownership is added explicitly.

PR classification compares the current merge commit with the actual PR base,
including stacked branches. Push classification compares the before and after
commits. Deletions and both sides of renames are included without API file-list
limits.

Every selected mandatory job must report success. Failure, cancellation,
unexpected skipping and missing results fail the gate. Reusable workflows also
expose completion markers from their validation jobs, so a skipped child job
cannot appear as successful validation. Each run includes its path selections
and gate result in the job summaries.

## Workflow development

Use native GitHub Actions triggers and path filters for workflow routing wherever
they can express the rule. Keep Docker build paths in the Docker workflow's
`pull_request.paths` list. Never use a Node script to select workflow paths.

## Docker builds

The workflow runs on PRs that change Docker packaging, dependencies, migrations,
production configuration, startup, database setup, worker or scheduler entry
points, or image acceptance and release checks. Taskfile, Helm and Compose edits
alone skip both builds. Ordinary application changes receive production
container testing at release time.

Release and manual runs always build amd64 and arm64, boot each image and test
the restricted upgrade from a published version. Scheduler acceptance uses the
tested amd64 image. Publication verifies the saved images and reuses them.

Pushes to main that change Docker inputs, dependency manifests, lockfiles or
the image workflow warm both architectures on native runners. These jobs
export BuildKit layers to `ghcr.io/damacus/med-tracker-buildcache` under
separate `amd64` and `arm64` tags. They do not publish application images.
PR, release and manual builds only read these caches and can build from
scratch on a miss.

GitHub Actions stores Cargo's registry, Git and target mounts separately
from the layers. Keys include the runner OS, architecture, Dockerfile and
Cargo.lock. A lockfile change can reuse dependencies from the same Dockerfile.
Cargo checks compatibility and builds the current executable. Each image
job reports mount restoration and build times, with BuildKit step reuse
and Cargo compilation time when available.

For native tests, only the host build on main saves the shared Rust dependency
cache. The unit, integration and browser jobs verify and unpack their own
test archives from the same run. GitHub retains these artefacts for one day.
A fresh workflow run rebuilds them instead of caching a second copy.

Run `task image:check image:release:check` for Ruby Minitest checks.
`task image:test` uses cnspec 14.17.0 with the OS provider 13.53.0 to scan
the local image in incognito mode. Install the provider with
`cnspec --auto-update=false providers install os@13.53.0`. Ruby tests exercise
the production executable and restricted database upgrade without compiling any test helpers.

## Local checks

Lefthook runs `task whitespace` before every commit. It checks staged, unstaged
and new untracked files for trailing spaces, extra blank lines at EOF and other
Git whitespace errors. Ignored files stay excluded unless already tracked.
The check uses a temporary index and object directory and leaves your staging
unchanged. Both temporary copies are removed when it exits. Fix any
reported files, including staged copies, before committing.

Run `rtk task whitespace` manually, or `rtk task whitespace BASE=origin/my-branch`
to include changes since the merge base with another branch. The default is
`HEAD`, so the commit hook needs no remote or main branch. Git whitespace
attributes and configuration apply. GitHub workflows do not run this check.
Run `rtk task test:whitespace` for its focused command-behaviour tests.

Run `task ci:check` with actionlint 1.7.12 installed to validate workflows and
CI scripts. Run `task ci:classify` or `task ci:markdown` with `CI_BASE` set to the
base commit; `CI_HEAD` defaults to `HEAD` and `CI_EVENT` defaults to PR comparison.
Set `CI_EVENT=push` for a before/after comparison. Run `task ci:gate` with
`CI_NEEDS` containing GitHub's JSON `needs` object.

Temporary routing, gate and deliberate-failure tests are removed after pipeline
verification. GitHub run links retain the verification evidence.
