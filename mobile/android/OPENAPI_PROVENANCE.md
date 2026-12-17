# Android OpenAPI generated-client provenance

- Pinned OpenAPI source: docs/api/openapi.v1.yaml
- Source revision: combined working-tree contract based on d6b827755c7ffeed27052197a815dbefa453997f
- Pinned OpenAPI SHA-256: 1ff8ee29837095520a4974cc5afe99758ff142544d5159a8e638a9c87e6d6214
- Derived generator-input SHA-256: 4089af12a2729c31d1d6a05fc567d66752a1c1cb227829e63b841defccea851c
- Generator input: -i /output/openapi-generator-input.yaml, derived from the exact canonical pin
- Generator-input adapter: mobile/android/scripts/api-generator-input.fish
- Transformed schemas: #/components/schemas/PortableImportUnprocessableResponse and #/components/schemas/MeasurementTrendData
- Transformation: closed oneOf responses become flat typed fields for Kotlin okhttp4/Moshi generation. The trend point model carries display-specific fields as optional values and decodes nullable direction as a string.
- Validation limitation: Android accepts display-specific fields as optional. The canonical OpenAPI schema enforces field exclusivity.
- Generator image: openapitools/openapi-generator-cli:v7.20.0@sha256:fa4add01856e44becf70674164df354d61bd37ba0f444d27be949801e013921b
- Generator: OpenAPI Generator 7.20.0
- Release generator configuration: mobile/android/openapi-generator-config.yaml plus openapi-generator-release.ignore
- Release-safe generated Kotlin artifacts: mobile/android/phone/src/main/kotlin/io/medtracker/client
