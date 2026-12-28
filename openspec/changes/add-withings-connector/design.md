# Design

## Context

Use the personal history authority in ADRs 0015 and 0023. A service connection is independent of sign-in credentials, household selection and device ownership. See [the decision](../../../docs/adrs/0034-connected-health-services.md) and [provider constraints](../../../docs/development/connected-services.md).

## Decisions

The Loco application owns server settings and transport. Register typed providers by stable name. Separate discovery, OAuth, pull, event notification and device ingestion capabilities. A future on-device connector can submit authorised observations without implementing OAuth. Reject a single interface with mandatory cloud operations. A second synthetic provider must exercise daily scores, contributing factors, relative metrics, multiple sessions, intervals, sparse samples and annotations.

Obtain one-use state bound to the session, account, person, date and selection. Verify the external subject before confirmation. Only an eligible adult may connect their own account. Require current declarations and proof of provider support for children. Block ambiguous identities. Do not infer permission from household management.

Keep the encrypted source data behind person-scoped RLS. Reuse typed measurement units and trend rules through explicit permitted projections. An ordinary manual record would be visible in household sync, reports and portable exports. A single JSON archive would defeat consent minimisation. Keep source identity, revision and timing independent of OAuth tokens. Split large series and protect recording content. Expose paged personal reads to first-party clients.

Queue work transactionally and carry only opaque identifiers. Fetch outside database locks. Serialise rotating credentials, recheck connection generation, authority and progress after the wait. Commit each page, cursor, import counts and safe audit together. Resume after failure. Coalesce webhook deliveries and retrieve from the provider. Clear credentials and invalidate pending jobs on disconnect. Erase source content, derived data and caches on valid deletion requests.

## Verification and open questions

Use the local simulator for normal development. Confirm registration, sharing, child profile selection, commercial entitlements, deletion signals and webhook reachability independently before enabling them. Never treat demo data as evidence of family authorisation. Keep release disabled until checks pass. See the separate deferred Oura change for compatibility examples.
