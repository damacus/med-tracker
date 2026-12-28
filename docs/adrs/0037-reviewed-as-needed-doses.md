# ADR 0037 — Preserve the reviewed as-needed dose

Status — Proposed in PR #3574

## Context

A prescription can change while a carer reviews it. A phone may also lose a
response after the server has recorded the dose and deducted stock.

## Decision

For as-needed assignments and PRN schedules, send the reviewed person,
prescribed medicine, decimal amount and unit together. The server locks the
source and checks those values and the administration kind before a new write.
The selected supply identifies the stock to deduct and may differ from the
prescribed medicine. Existing callers may omit the entire expectation group.

The phone saves the submission ID, original request and review identity in
private storage before sending. It keeps an uncertain submission scoped to the
server, account and household. Only an explicit retry may resend it. The server
reauthorises replay and compares the original record, including alternate stock.
A conflicting submission cannot silently become a new dose.

Schedule reads provide the effective calendar zone and whether a dosage option
is linked. Clients use this zone for occurrence dates and obtain replacement
options through the existing scoped dosage catalogue.

## Consequences

A conflict requires a fresh review. If the phone cannot verify pending records
or distinguish eligible locations, it must explain the problem and withhold
the affected recording action. The [API contract](../api/openapi.v1.yaml)
defines the request fields.
