# ADR 0034 — Person-owned health connections

Proposed · 28 December 2026

A shared scale does not identify the person who authorised data sharing. Link a verified external profile to one tracked person and record the authorising account separately. Use stable external subject identifiers. A household role, shared device, email or similar reading cannot establish identity.

A person manages their own connection. A minor's guardian needs an effective declaration, permission to use that data and a provider flow that proves the child's separate identity. A change of guardian requires fresh authorisation. Recheck authority and the connection generation at every commit. A membership switch must never move readings between people.

Use capability-specific adapters. Cloud services can pull pages after OAuth and receive notifications. Phone applications can supply authorised observations using platform permissions. Neither route grants sign-in rights. Keep the provider's credentials outside Better Auth and the portable care record.

See [personal history](0023-personal-care-history-and-guardian-access.md) and [the provider guide](../development/connected-services.md).
