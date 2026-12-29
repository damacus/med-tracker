# Interaction completion checks

## Purpose

An extra request arriving after expected trace evidence can escape verification and be discarded by the next observation.

## ADDED Requirements

### Requirement: Interaction completion checks

The interaction observer SHALL reject late extra requests within its documented completion interval without relaxing existing budgets.

#### Scenario: Expected behaviour
- **WHEN** an unexpected tracked request starts just after expected trace evidence is available
- **THEN** the current assertion fails before the next observation can discard it

#### Scenario: Additional coverage
- **WHEN** the expected request sequence and callback evidence complete without extra traffic
- **THEN** the assertion passes with the original callback and navigation limits
