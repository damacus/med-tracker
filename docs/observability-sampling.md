# OpenTelemetry trace sampling

Set `MEDTRACKER_OTEL_TRACE_SAMPLE_RATIO` to a number from `0.0` to `1.0`
to control trace export volume. The default is `1.0`. For example, set
`0.1` to sample approximately one in ten traces. Missing or invalid values
fall back to the default.

Restart the process after changing the setting. Check volume in the collector
and correlate sampled requests with structured logs using the trace ID. See
[Application observability](operations/application-observability.md) for
endpoint configuration.
