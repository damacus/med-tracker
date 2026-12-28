# Proposal

## Why

Typing a self-hosted address on a phone is error-prone. People should be able to find their server on the LAN or scan its address from a signed-in desktop without sharing credentials.

## What Changes

- Let operators enable a Bonjour announcement from the web process.
- Then show an address and locally generated QR code in the signed-in desktop profile.
- Coordinate with the iOS change `ios-instance-setup`. This request came directly from the owner without an originating issue.
- Exclude password transfer, automatic sign-in, multicast relays and simultaneous accounts.

## Capabilities

### New Capabilities

- `instance-discovery` — Publish the configured origin over Bonjour and desktop QR.

### Modified Capabilities

None.

## Impact

Web process lifecycle, deployment settings, local mDNS and QR libraries and profile presentation. Existing HTTP and OAuth contracts remain unchanged.
