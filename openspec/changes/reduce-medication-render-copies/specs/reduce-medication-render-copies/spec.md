# Medication detail rendering

## Purpose

Build a small dialog context and borrow cached translations where possible.

## ADDED Requirements

### Requirement: Medication detail rendering

The detail view SHALL supply only the dose fields needed by the dialog while preserving medicine content, tokens and live authorisation.

#### Scenario: Medication detail rendering under load

- **WHEN** a user opens a medicine or refreshes its options
- **THEN** the dialog retains its applicable forms and errors without a second copy of the page or full catalogue
