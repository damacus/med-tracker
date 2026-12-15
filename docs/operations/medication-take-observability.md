# Medication take observability

The medication take API emits structured events during a dose-recording
request. Use these events to follow a request through the
[application logs](application-observability.md).

| Event | Meaning |
| --- | --- |
| `medtracker.dose.attempted` | The take handler received a request. |
| `medtracker.dose.committed` | A new take was created and the transaction committed. |
| `medtracker.dose.replayed` | An idempotent request returned the existing take. |
| `medtracker.dose.blocked` | Care validation blocked the request. |
| `medtracker.dose.rolled_back` | The new take was rolled back after the audit write failed. |

Filter by the event name and use the trace identifier when available.
An attempt can also end in a response error. Use the API response and
associated request telemetry when there is no dose outcome event. The
events are operational evidence. Review household audit and clinical
history through their own authorised views.
