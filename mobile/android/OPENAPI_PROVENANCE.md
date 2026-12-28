# Android OpenAPI generated-client provenance

- Pinned OpenAPI source: docs/api/openapi.v1.yaml
- Source revision: working tree based on 8b32809f110ecd4f71de5adf81f535358de6e6b5
- Pinned OpenAPI SHA-256: 7a82f2c89cac11229f6413e51de9b8b6539c1884c5d995deb4827d2880cf2c02
- Derived generator-input SHA-256: 40aa49ef530f30a10fd070b07b3619523dc1154f2904cbabf96af39b492384c8
- Generator input: -i /output/openapi-generator-input.yaml, derived from the exact canonical pin
- Generator-input adapter: mobile/android/scripts/api-generator-input.fish
- Transformed schemas: #/components/schemas/PortableImportUnprocessableResponse and #/components/schemas/MeasurementTrendData
- Transformation: closed oneOf responses become flat typed fields for Kotlin okhttp4/Moshi generation. The trend point model carries display-specific fields as optional values and decodes nullable direction as a string.
- Validation limitation: Android accepts display-specific fields as optional. The canonical OpenAPI schema enforces field exclusivity.
- Generator image: openapitools/openapi-generator-cli:v7.20.0@sha256:fa4add01856e44becf70674164df354d61bd37ba0f444d27be949801e013921b
- Generator: OpenAPI Generator 7.20.0
- Release generator configuration: mobile/android/openapi-generator-config.yaml plus openapi-generator-release.ignore
- Kotlin enum template: mobile/android/openapi-templates/jvm-common/infrastructure/SerializerHelper.kt.mustache. Preserves unknown enum fallback and supports nullable enum fields independent of client construction order.
- Release-safe generated Kotlin artifacts: mobile/android/phone/src/main/kotlin/io/medtracker/client
