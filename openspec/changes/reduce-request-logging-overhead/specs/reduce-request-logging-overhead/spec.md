# Request logging

## Purpose

Measure the writer and reduce interference from logging while preserving privacy and whole records.

## ADDED Requirements

### Requirement: Request logging

Request logging SHALL retain structured redaction, trace correlation and whole JSON lines while handling output pressure without disrupting clinical operations.

#### Scenario: Request logging under load

- **WHEN** the log destination slows or fails
- **THEN** request processing can continue and delivery limits and shutdown behaviour are explicit
