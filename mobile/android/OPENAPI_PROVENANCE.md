# Android OpenAPI generated-client provenance

- Pinned OpenAPI source: docs/api/openapi.v1.yaml
- Source revision: working tree based on e18ad9dfc05643dc971082f2c3fb8a8ae1181e3a
- Pinned OpenAPI SHA-256: 45612425b20623fe6f199ce8bb56ba3d4e92e6fa38f438e7879a00b26ef1c1dd
- Derived generator-input SHA-256: ae9d98925993ac0d989bc5a3d0e26a67f8eda7b323741361ecede1b6a9b8f0ef
- Generator input: -i /output/openapi-generator-input.yaml, derived from the exact canonical pin
- Generator-input adapter: mobile/android/scripts/api-generator-input.fish
- Single transformed schema: #/components/schemas/PortableImportUnprocessableResponse
- Transformation: closed oneOf becomes the previous flat optional typed data/error fields for Kotlin okhttp4/Moshi generation only
- Validation limitation: Android retains its previous permissive decoder; the canonical server and Swift contract remain strict. The derived input is not validation-equivalent or byte-identical to the canonical source.
- Generator image: openapitools/openapi-generator-cli:v7.20.0@sha256:fa4add01856e44becf70674164df354d61bd37ba0f444d27be949801e013921b
- Generator: OpenAPI Generator 7.20.0
- Generation execution: Maven Central CLI JAR verified by checksum. The CLI reproduced the previous generated client byte for byte before regenerating from the updated contract.
- Release generator configuration: mobile/android/openapi-generator-config.yaml plus openapi-generator-release.ignore
- Release-safe generated Kotlin artifacts: mobile/android/phone/src/main/kotlin/io/medtracker/client
