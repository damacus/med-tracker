# Future Oura connector

## Context

The [Oura API v2](https://cloud.ouraring.com/v2/docs) exposes time series, daily documents and events. Check the current [authorisation guide](https://cloud.ouraring.com/docs/authentication) and [membership conditions](https://support.ouraring.com/hc/en-us/articles/4415266939155-The-Oura-API) before implementation. The current membership requirement affects Gen3 and newer rings.

## Decisions

Register a cloud provider using the shared OAuth, pull and notification capabilities. Request only scopes for selected data. Confirm one verified provider identity per person. Device possession and a shared household grant no authority. Recheck current permissions before network work and again before committing the page. Record access without clinical values. Keep membership suspension distinct from revocation or an empty day.

| Oura information | Shared representation |
| --- | --- |
| Daily readiness, sleep and activity scores | Local date, score and optional named contributors |
| Temperature deviation | Relative measurement with its supplied unit and reference |
| Sleep periods and naps | Distinct sessions crossing dates, with stage intervals |
| Heart rate and HRV | Timed samples with explicit gaps and original cadence |
| Stress and recovery | Summaries over the provider period |
| Activity, workouts and rest mode | Daily totals, sessions and date ranges |
| Tags | Timestamped annotations with optional end |
| Oxygen saturation | Individual readings or daily aggregates as supplied |

Use provider document identities and revisions. Retain observation time independently of sync time. Follow next-page tokens. Commit records and progress together. Fetch changes after webhooks and recover missed updates. Do not infer deletion from data delays or gaps. Where two delivery routes identify the same original record, keep their source links without counting it twice. Never sum overlapping daily totals.

## Alternatives and unresolved items

A separate Oura schema would couple the product to a vendor. A common mandatory OAuth interface would exclude phone-local readers. Exercise the shapes through a synthetic connector in the Withings work. Before implementing Oura verify current scopes, rate limits, event authenticity, deletion and retention obligations, approval requirements and per-person disclosure rights. This proposal grants no access.
