# Design

## Context

The medication page builds a detail model on submission. Dashboard doses resolve a selected assignment before the occurrence command. Stock adjustment carries the original stock version. Each handler starts with session and household admission.

## Goals / Non-Goals

Measure the authenticated POST through response creation and preserve outcomes. Keep separate any streamed dashboard refresh or redirect destination. Exclude bulk stock checks, refills, unrelated APIs, load testing and latency claims.

## Decisions

Use the existing restricted full-boot harness with real form tokens, session cookies and synthetic clinical records. Isolate each request span and verify durable effects outside it. Record sample sizes, zero failed callbacks for successful operations and before and after counts. Use separate cases for replay and stale input.

Separate page-only projection from data required for mutation. Share session and slug lookup in a transaction only where the normal write transaction still binds RLS and checks live account, membership, permissions and session again. Use the joined membership query where equivalent to the standard checks. Repeat it at existing revalidation points and keep the separate session validation. Report combined counts independently to avoid adding overlapping savings. Keep canonical commands responsible for row locks, stock, occurrence state, audit and synchronization. Reject reusing GET permissions, browser-supplied quantities without validation or skipping post-lock checks.

## Risks / Trade-offs

A stale form or a concurrent change can invalidate the original target. Preserve denial, safe conflict presentation, rollback and retry behaviour. Never expose another household's data or clinical details in metrics. Prefer a higher measured count over relaxing any guard. Each change is independently reversible. No open product decisions.
