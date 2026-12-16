# Application observability

MedTracker writes structured operational events to standard output. It can
also export OpenTelemetry traces and metrics over HTTP. Keep application
logs separate from [Security audit](../audit-trail.md) and clinical records.

## Configure export

Set these values in the deployment environment before starting MedTracker.

| Setting | Purpose |
| --- | --- |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | Collector base URL for traces. MedTracker appends `/v1/traces`. |
| `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT` | Exact trace endpoint. Overrides the trace URL derived from the base. |
| `OTEL_EXPORTER_OTLP_METRICS_ENDPOINT` | Exact metrics endpoint, including `/v1/metrics` when that is the collector's path. |
| `OTEL_EXPORTER_OTLP_HEADERS` | Comma-separated `key=value` pairs. Put any credentials in the deployment secret store. |
| `OTEL_EXPORTER_OTLP_TIMEOUT` | Export timeout in milliseconds. Defaults to `10000`. |
| `OTEL_SERVICE_INSTANCE_ID` | Optional instance identifier, such as the pod name. |

Without an endpoint for a signal, MedTracker leaves that export off. See
[Trace sampling](../observability-sampling.md) for the sampling setting.

## Read logs

The application logger writes one JSON object per line. Filter on
`resource.service.name` and `resource.service.version` to identify
MedTracker and its version. Use `body` or `attributes["event.name"]` to
find events, and `severity_text` to filter by severity. When available,
`trace_id` and `span_id` correlate logs with traces. Deployment environment
and optional service instance are fields in `resource`.

The logger and span exporter allow selected attributes. Keep raw request
paths, payloads, credentials, identifying information and clinical content
out of operational fields and evidence. Review the allowlist in
`src/telemetry/keys.rs` when adding fields.

## Verify your installation

1. Confirm the running image and collector configuration for the web and
   worker processes.
2. Open the sign-in page in the installation under test and confirm the
   request appears in the application log. If tracing is enabled, look for a
   sampled request trace in the collector.
3. Check that enabled metrics arrive with the expected deployment identity.
4. Exercise signed-in and worker workflows with test accounts and synthetic
   data in an isolated environment.

See [Medication take observability](medication-take-observability.md) for
dose-recording events and [Notification delivery](notification-delivery.md)
for reminder checks.
