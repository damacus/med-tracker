#!/usr/bin/env fish

argparse 'source=' 'output=' -- $argv
or exit 64
if not set -q _flag_source; or not set -q _flag_output
    echo 'Missing generator-input --source or --output' >&2
    exit 64
end
if not test -f "$_flag_source"; or test (path resolve "$_flag_source") = (path resolve "$_flag_output")
    echo 'Generator input requires an existing source and a separate output' >&2
    exit 1
end
set -l document (string collect <"$_flag_source")
or exit 1
printf '%s\n' "$document" | cmp -s "$_flag_source" -
or begin
    echo 'Canonical generator input must have exactly one final newline' >&2
    exit 1
end
if test (string match --all --regex -- '(?m)^    PortableImportUnprocessableResponse:$' "$document" | count) -ne 1
    echo 'Expected exactly one canonical portable-import response schema' >&2
    exit 1
end
set -l canonical '    PortableImportUnprocessableResponse:
      oneOf:
        - $ref: "#/components/schemas/PortableImportResultResponse"
        - $ref: "#/components/schemas/ErrorEnvelope"
    PortableImportResult:'
set -l flat '    PortableImportUnprocessableResponse:
      type: object
      additionalProperties: false
      properties:
        data:
          $ref: "#/components/schemas/PortableImportResult"
        error:
          $ref: "#/components/schemas/Error"
    PortableImportResult:'
set -l derived (string replace -- "$canonical" "$flat" "$document" | string collect)
if test "$derived" = "$document"
    echo 'Canonical portable-import response drifted; review the generator-input adaptation' >&2
    exit 1
end
set -l trend_canonical '    MeasurementTrendData:
      oneOf:
        - $ref: "#/components/schemas/MeasurementTrendReadingsAndAverage"
        - $ref: "#/components/schemas/MeasurementTrendAverageOnly"
        - $ref: "#/components/schemas/MeasurementTrendDirectionOnly"
    MeasurementTrendReadingsAndAverage:'
set -l trend_flat '    MeasurementTrendData:
      type: object
      additionalProperties: false
      required: [kind, period, display, points]
      properties:
        kind: { type: string, enum: [body_weight] }
        period: { type: string, enum: [rolling_7d, calendar_week] }
        display: { type: string, enum: [readings_and_average, average_only, direction_only] }
        points:
          type: array
          items:
            $ref: "#/components/schemas/MeasurementTrendPoint"
        unit: { type: string, enum: [kg] }
        readings:
          type: array
          items:
            $ref: "#/components/schemas/MeasurementTrendReading"
    MeasurementTrendPoint:
      type: object
      additionalProperties: false
      required: [start_date, end_date, recorded_days, possible_days, in_progress]
      properties:
        start_date: { type: string, format: date }
        end_date: { type: string, format: date }
        recorded_days: { type: integer, minimum: 0, maximum: 7 }
        possible_days: { type: integer, minimum: 0, maximum: 7 }
        in_progress: { type: boolean }
        average: { type: string, nullable: true }
        direction: { type: string, nullable: true }
        position: { type: integer, minimum: 0, nullable: true }
    MeasurementTrendReadingsAndAverage:'
if test (string match --all --regex -- '(?m)^    MeasurementTrendData:$' "$derived" | count) -ne 1
    echo 'Expected exactly one canonical weight-trend data schema' >&2
    exit 1
end
set -l trend_derived (string replace -- "$trend_canonical" "$trend_flat" "$derived" | string collect)
if test "$trend_derived" = "$derived"
    echo 'Canonical weight-trend data drifted; review the generator-input adaptation' >&2
    exit 1
end
set -l restored_trend (string replace -- "$trend_flat" "$trend_canonical" "$trend_derived" | string collect)
set -l restored (string replace -- "$flat" "$canonical" "$restored_trend" | string collect)
if test "$restored" != "$document"
    echo 'Generator-input adaptation did not preserve the remaining canonical document' >&2
    exit 1
end
printf '%s\n' "$trend_derived" >"$_flag_output"
