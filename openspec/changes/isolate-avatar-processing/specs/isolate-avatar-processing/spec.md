# Avatar processing

## Purpose

Move expensive image work off async workers, limit concurrent processing and compute checksums only where needed.

## ADDED Requirements

### Requirement: Avatar processing

Photo processing SHALL preserve size, format and pixel validation, storage integrity and current authorisation while limiting concurrent CPU work.

#### Scenario: Avatar processing under load

- **WHEN** photo requests overlap or access changes during storage access
- **THEN** other requests can progress and only currently authorised images are returned
