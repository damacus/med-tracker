# Proposal

## Why

A second connector will bring sleep and recovery data into personal history. This is a follow-up to the [Withings change](../add-withings-connector/proposal.md) requested during MED-5 planning. It has no separate originating GitHub issue.

## What Changes

Read selected Oura observations through the shared service framework. This proposal is deferred. The Withings release includes no Oura credentials, network calls, configuration, controls or provider-specific tables.

## Capabilities

### New Capabilities

- `oura-connector` — Read selected Oura observations through the shared service framework.

### Modified Capabilities

None.

## Impact

Future work adds a cloud connector, consent and account-specific sync. Existing storage, personal history, restrictions and access controls must be reused. No device control or write-back.
