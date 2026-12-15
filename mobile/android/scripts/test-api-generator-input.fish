#!/usr/bin/env fish

set -l script_dir (dirname (status filename))
set -l android_root (realpath "$script_dir/..")
set -l adapter "$script_dir/api-generator-input.fish"
set -l temporary_root (mktemp -d)

function cleanup --on-event fish_exit
    rm -rf "$temporary_root"
end

if not test -f "$adapter"
    echo 'Missing Android generator-input adapter' >&2
    exit 1
end

fish --no-config "$adapter" --source "$android_root/openapi.v1.yaml" --output "$temporary_root/first.yaml"
or exit 1
fish --no-config "$adapter" --source "$android_root/openapi.v1.yaml" --output "$temporary_root/second.yaml"
or exit 1
cmp -s "$temporary_root/first.yaml" "$temporary_root/second.yaml"
or exit 1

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
set -l derived (string collect <"$temporary_root/first.yaml")
set -l restored_trend (string replace -- "$trend_flat" "$trend_canonical" "$derived" | string collect)
set -l restored (string replace -- "$flat" "$canonical" "$restored_trend" | string collect)
printf '%s\n' "$restored" >"$temporary_root/restored.yaml"
cmp -s "$android_root/openapi.v1.yaml" "$temporary_root/restored.yaml"
or begin
    echo 'Generator-input adaptation changed unrelated canonical bytes' >&2
    exit 1
end

set -l original (string collect <"$android_root/openapi.v1.yaml")
printf '%s\n%s\n' "$original" "$canonical" >"$temporary_root/duplicate.yaml"
if fish --no-config "$adapter" --source "$temporary_root/duplicate.yaml" --output "$temporary_root/rejected.yaml" >/dev/null 2>&1
    echo 'Duplicate target schema unexpectedly passed' >&2
    exit 1
end
printf '%s\n%s\n' "$original" "$trend_canonical" >"$temporary_root/duplicate-trend.yaml"
if fish --no-config "$adapter" --source "$temporary_root/duplicate-trend.yaml" --output "$temporary_root/rejected.yaml" >/dev/null 2>&1
    echo 'Duplicate weight-trend schema unexpectedly passed' >&2
    exit 1
end
set -l trend_drifted (string replace -- "$trend_canonical" (string replace '      oneOf:' '      anyOf:' "$trend_canonical" | string collect) "$original" | string collect)
printf '%s\n' "$trend_drifted" >"$temporary_root/drifted-trend.yaml"
if fish --no-config "$adapter" --source "$temporary_root/drifted-trend.yaml" --output "$temporary_root/rejected.yaml" >/dev/null 2>&1
    echo 'Changed weight-trend schema unexpectedly passed' >&2
    exit 1
end
set -l changed (string replace -- '    PortableImportUnprocessableResponse:' '    UnexpectedPortableResponse:' "$original" | string collect)
printf '%s\n' "$changed" >"$temporary_root/missing.yaml"
if fish --no-config "$adapter" --source "$temporary_root/missing.yaml" --output "$temporary_root/rejected.yaml" >/dev/null 2>&1
    echo 'Missing target schema unexpectedly passed' >&2
    exit 1
end
set -l drifted (string replace -- "$canonical" (string replace '      oneOf:' '      anyOf:' "$canonical" | string collect) "$original" | string collect)
printf '%s\n' "$drifted" >"$temporary_root/drifted.yaml"
if fish --no-config "$adapter" --source "$temporary_root/drifted.yaml" --output "$temporary_root/rejected.yaml" >/dev/null 2>&1
    echo 'Changed target schema unexpectedly passed' >&2
    exit 1
end

printf '%s\n' "$original" '    UnrelatedUnion:
      oneOf:
        - type: string
        - type: integer' >"$temporary_root/unrelated.yaml"
fish --no-config "$adapter" --source "$temporary_root/unrelated.yaml" --output "$temporary_root/unrelated-derived.yaml"
or exit 1
set -l unrelated (string collect <"$temporary_root/unrelated-derived.yaml")
set -l unrelated_restored_trend (string replace -- "$trend_flat" "$trend_canonical" "$unrelated" | string collect)
set -l unrelated_restored (string replace -- "$flat" "$canonical" "$unrelated_restored_trend" | string collect)
printf '%s\n' "$unrelated_restored" >"$temporary_root/unrelated-restored.yaml"
cmp -s "$temporary_root/unrelated.yaml" "$temporary_root/unrelated-restored.yaml"
or exit 1

echo 'Android generator-input integrity and drift rejection tests passed'
