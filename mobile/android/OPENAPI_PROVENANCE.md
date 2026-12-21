# Android OpenAPI generated-client provenance

- Pinned OpenAPI source: docs/api/openapi.v1.yaml
- Source revision: 5e44eb6c37d16e1214958f5c637ecc02564463b8
- Pinned OpenAPI SHA-256: c66cc93662b010d095996aa3bedd777be9d6bfe8f8963357cf2001afb711d0bb
- Derived generator-input SHA-256: b742bdc275e547e408b03e1c0c4aa43cb27a948754b6966cf0e2725e7447ce33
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
