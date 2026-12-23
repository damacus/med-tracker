# Signed-in search evaluation

Use a private disposable checkout. The manual test creates 1,000 accounts, 775 households and 10,000 assignments using the integration suite's fixture administrator. The application uses restricted runtime credentials. No manual step should target an existing database.

Run the Node tests and verify the hash against [the frozen protocol](../../openspec/changes/improve-household-search-quality/protocol.md) before seeding.

```fish
rtk proxy node --test scripts/search-quality/*.test.mjs
rtk proxy node scripts/search-quality/manifest.mjs --checksum
```

Use Node 26 and local Playwright Core with its matching Chromium executable. Create a new private directory outside the repository (mode 0700) per run. Set `SEARCH_QUALITY_DIR` to that directory. If the launcher clears this variable, put `{"dir":"/absolute/private/run/directory"}` in `scripts/search-quality/local.json` in the **disposable** checkout. Write `run.json` inside the private directory, replacing placeholders with local values.

```json
{
  "checksum": "frozen SHA-256",
  "playwright": "/absolute/path/to/playwright-core/index.mjs",
  "executablePath": "/absolute/path/to/chrome-headless-shell",
  "splits": ["validation", "development"],
  "surfaces": ["desktop", "mobile", "json", "html"]
}
```

The default suite ignores this large fixture. In the disposable checkout only, remove the ignore attribute from `household_search_quality`. Set the PostgreSQL service to two CPUs and 2 GiB of memory and RustFS to one CPU and 1 GiB in that checkout's Compose file. Run from Fish on this Mac.

```fish
rtk proxy env MEDTRACKER_POSTGRES_IMAGE=postgres:18-alpine NEXTEST_SUCCESS_OUTPUT=immediate node ~/.local/lib/medtracker-verification/slots.mjs test:integration TARGET=care_api FILTER=household_search_quality
```

Use `"smoke":true` for a wiring check only. After selecting and fixing the candidate commit, supply its SHA in `frozenCandidate` for both paired test runs and set `splits` to `["test"]`. Keep the scored JSONL private. It contains synthetic case keys and measurements. Never save the process input, session cookies, application responses, queries or request paths. Use fresh output paths and publish aggregate results only.

```fish
rtk proxy node scripts/search-quality/compare.mjs before/test.jsonl after/test.jsonl changes.jsonl > comparison.json
rtk proxy node scripts/search-quality/workload-report.mjs before/workload.jsonl after/workload.jsonl > usage.json
```

Report differences in proportions multiplied by 100 for percentage points. Browser first-prefix and keystroke fields describe simulated typing. The browser opens the real search dialog and captures the selected navigation event without loading the destination. Mobile is Chromium emulation. Analyze browser sampling separately from complete HTTP results.

## Timed runs

Run separately with empty `splits`, `workload` and `calibrate` set to true. Set `reverse` on the second revision. Use `only` with an array of window names for interrupted runs. The report rejects incomplete pairs by default. Never interpret a partial report as release evidence.

Two observers are required for timed runs. Both append numeric data only in the private directory.

- Sample the verification launcher's host status, competing containers and the fixture PostgreSQL cgroup CPU counter every five seconds. Append `{at,quiet,busy,cpuMs}` to `host.jsonl`. Use Unix milliseconds, consecutive quiet sample count, a boolean disturbance flag and cumulative CPU milliseconds. Follow the protocol thresholds. Create `stop` immediately on pressure, swap-outs or observer failure.
- In the disposable checkout only, observe completed search JSON and labels requests inside the existing request trace database scope. Append one `{calls,db,errors,server}` row to `metrics.jsonl` using the telemetry snapshot and elapsed server milliseconds. Include completed work after client cancellation. Do not add response headers or ship an observer in the server.

Window CPU includes normal background work, browser page setup and sampling margins. Callback counts cover JSON and labels only. The existing telemetry does not count returned rows or separately attribute pool wait. Treat missing evidence explicitly in any decision.
