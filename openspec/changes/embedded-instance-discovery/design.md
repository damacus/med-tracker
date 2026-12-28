# Design

## Context

MedTracker already derives the OAuth issuer from its public origin. The app uses a build setting and a single session vault. A reverse proxy can terminate TLS on a different host or port.

## Goals / Non-Goals

Support nearby setup first and desktop QR second. Keep manual entry usable independently. Leave sign-in, household authorisation, audit records and token issuance unchanged.

## Decisions

Use a shared contract across embedded-instance-discovery and ios-instance-setup. Advertise _medtracker._tcp.local. with TXT v=1 and origin=https://example.org:8443 (example). The SRV port matches HTTPS. Encode only the canonical HTTPS origin in QR. Exclude paths, user information, query, fragments, identifiers and tokens. No new HTTP endpoints or pairing records.

Own registration for the lifetime of Loco web serving. Avoid a separate publisher and avoid forcing host networking. Default off. An operator enables a single advertiser with LAN multicast access and a neutral display name. Use the configured origin, never request headers. Generate QR locally within an authenticated profile view without additional database reads, transactions or remote image requests.

## Risks / Trade-offs

Multicast is link-local and reveals the presence of the service. Warn operators and retain manual and QR alternatives. A trusted certificate alone cannot identify the intended server. Users confirm the origin before sign-in. Multiple replicas may duplicate announcements, so clients deduplicate. Disable advertising to roll back without affecting existing sessions. Physical LAN and camera verification remains outstanding.
