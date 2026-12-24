# Design

## Context

The browser follows medication redirects before navigating again. A dosage save can fetch the list, navigate to detail and fetch the list again. Inline panels parse whole documents. Profile saves refetch shortcuts. The dashboard records a dose before streaming a second read.

## Goals / Non-Goals

Reduce repeated work and verify the complete result. Keep native forms, current clinical behaviour and the security requirements of ADR 0031. Exclude production traffic, load testing and timing claims.

## Decisions

Use an explicit enhanced response contract with a server-selected local destination after commit. Never treat an opaque redirect as proof of success. Preserve normal redirects for native submissions. Retain the same authorised loaders for direct and partial responses and isolate cache variants. Update dependent visible state together and guard against stale responses. Use the profile response only when it belongs to the current context. Keep separate dashboard admission after commit and all freshness checks, including shared schedule effects.

Use real browser journeys and restricted PostgreSQL fixtures, recording per-action request and navigation counts and instrumented database callbacks including response bodies. Distinguish application requests from static assets. Compare matching fixtures against the parent revision. Do not infer timings from counts.

## Risks / Trade-offs

Stale forms can overwrite changes, a lost response can cause retries and a partial refresh can preserve revoked content. Verify negative cases, keep existing recovery and never cache authority. Ship independently reviewed slices with full local CI and reversible changes.
