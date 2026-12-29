# Design

## Context

An extra request arriving after expected trace evidence can escape verification and be discarded by the next observation.

## Goals / Non-Goals

Extend the browser test observer through a defined completion interval and exercise a delayed duplicate with a clean control. No changes to clinical actions or authorisation policy.

## Decisions

Keep exact request order, existing redirect, trace and failure checks and separate streamed-body tests. Require callers to reach the usable UI first. Define a finite observation window, test both sides deterministically and report detection and verification overhead. Avoid attributing unrelated later actions to a completed interaction. No application behaviour changes.

## Risks / Trade-offs

A quiet interval adds test time and cannot detect arbitrary future traffic. Avoid global network idle and measure the trade-off.
