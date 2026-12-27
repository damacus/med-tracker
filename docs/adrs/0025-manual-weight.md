# ADR 0025 — Manual weight readings

15 December 2026 · Proposed

## Context

Routine readings can occur independently of an illness or a treatment. A
person may record the same observation offline and later correct it from
another device. Two observations can also have the same time and value.

## Decision

Give each observation a client-generated UUID. Keep it on retry, including
when changing transport. A second observation needs a new UUID. Compare the
original input and creator on a repeated create. Return only the identity
when they match, even after a correction or deletion. An old sync receipt
describes a past effect. Recheck authority before returning it and reconcile
the current state separately.

Store the entered decimal and unit, the exact mass in kilograms, observation
instant, offset, named zone and local date. Use the observation's local date
for date ranges. Accept one mass component in kilograms or avoirdupois pounds.
Require the current ETag to correct or delete a reading. Preserve the original
author and record the correcting actor separately.

Apply current household care authority on each operation. Personal history
uses the separate [personal history authority](0023-personal-care-history-and-guardian-access.md)
so household removal does not erase a person's records or give the receiving
household access to the previous household's notes.

Clients explicitly request measurements on both snapshot and change reads.
Revalidate access on reconnect, discard inaccessible records and pending work,
then reconcile changes inclusively from the snapshot cursor. A disconnected
device cannot know about a withdrawal until it reconnects.

## Consequences

Health overview shows the latest weight in Measurements by default. When
the dedicated Weight tile is visible it takes priority. A saved Average only
or Direction only preference hides individual weights from both tiles.
Both history views display the readings to authorised viewers. The option
to hide figures belongs on the future trend graph.

Web forms accept up to two decimal places in kilograms or pounds. Both history
views round for display. Preserve the original mass and
observation time when a correction leaves the displayed fields unchanged.

Charts, episode links, device imports and other measurement kinds are separate
decisions.

## Standalone temperature and blood pressure

Temperature and blood pressure use the same reading identity, version and
access rules. Blood pressure stores systolic, diastolic and optional pulse
together. Corrections replace the complete observation and cannot change its
kind. Each observation retains the entered decimal values and units.
Temperature also returns a Celsius value for comparison.

Check the observation date against today in the observation's named zone.
Require its offset to match that zone at the recorded instant. An observation
can be recorded for any time on its local date, including later that day.

When deleting a reading, clear its clinical values, observation time and zone,
context and note. Retain the identity, attribution, version and retry
fingerprint for accountability and to prevent a replay from restoring it.
Clinical content stays out of audit records and sync change metadata.

The existing default measurement history and sync feed continue to return
Weight. Clients pass the kind when requesting a different history. Clients
pass both `measurements=true` and `measurement_catalogue=true` on the sync
snapshot and change endpoints to receive all supported manual kinds.
Enabling the catalogue starts with a fresh snapshot.
