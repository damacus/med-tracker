# Design

## Context

The medicine page copies the translation catalogue repeatedly and duplicates the full page for the dose dialog.

## Goals / Non-Goals

Preserve clinical behaviour and access checks. No changes to live data, deployments or full capacity testing.

## Decisions

Build a small dialog context and borrow cached translations where possible. Compare ordinary and populated option detail reads. Check localisation, form values, access, callback limits and allocation counts.

## Risks / Trade-offs

Use the same disposable fixtures and build profile on both revisions. Keep timing out of CI assertions. Report measurement limits and retain security checks even when they cost more.
