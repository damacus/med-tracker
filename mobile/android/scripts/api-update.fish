#!/usr/bin/env fish

set -l script_dir (dirname (status filename))
set -l android_root (realpath "$script_dir/..")
set -l repo_root (realpath "$android_root/../..")
set -l temporary_root (mktemp -d)
set -l image 'openapitools/openapi-generator-cli:v7.20.0@sha256:fa4add01856e44becf70674164df354d61bd37ba0f444d27be949801e013921b'
set -l release_output "$android_root/phone/src/main/kotlin/io/medtracker/client"
set -l source_revision (git -C "$repo_root" log -1 --format=%H -- docs/api/openapi.v1.yaml)
set -l source_checksum (shasum -a 256 "$repo_root/docs/api/openapi.v1.yaml" | string split -m1 ' ')[1]

function cleanup --on-event fish_exit
    rm -rf "$temporary_root"
end

cp -p "$repo_root/docs/api/openapi.v1.yaml" "$android_root/openapi.v1.yaml"
fish --no-config "$script_dir/api-generator-input.fish" --source "$android_root/openapi.v1.yaml" --output "$temporary_root/openapi-generator-input.yaml"
or exit 1
set -l derived_checksum (shasum -a 256 "$temporary_root/openapi-generator-input.yaml" | string split -m1 ' ')[1]
docker run --rm --user (id -u):(id -g) -v "$android_root:/android:ro" -v "$temporary_root:/output" $image generate -i /output/openapi-generator-input.yaml -g kotlin --template-dir /android/openapi-templates -c /android/openapi-generator-config.yaml --global-property apiDocs=false,modelDocs=false -o /output/release --ignore-file-override /android/openapi-generator-release.ignore
or exit 1
rm -rf "$release_output"
mkdir -p (dirname "$release_output")
cp -R "$temporary_root/release/src/main/kotlin/io/medtracker/client" "$release_output"
printf '%s\n' '# Android OpenAPI generated-client provenance' '' '- Pinned OpenAPI source: docs/api/openapi.v1.yaml' "- Source revision: $source_revision" "- Pinned OpenAPI SHA-256: $source_checksum" "- Derived generator-input SHA-256: $derived_checksum" '- Generator input: -i /output/openapi-generator-input.yaml, derived from the exact canonical pin' '- Generator-input adapter: mobile/android/scripts/api-generator-input.fish' '- Transformed schemas: #/components/schemas/PortableImportUnprocessableResponse and #/components/schemas/MeasurementTrendData' '- Transformation: closed oneOf responses become flat typed fields for Kotlin okhttp4/Moshi generation. The trend point model carries display-specific fields as optional values and decodes nullable direction as a string.' '- Validation limitation: Android accepts display-specific fields as optional. The canonical OpenAPI schema enforces field exclusivity.' "- Generator image: $image" '- Generator: OpenAPI Generator 7.20.0' '- Release generator configuration: mobile/android/openapi-generator-config.yaml plus openapi-generator-release.ignore' '- Kotlin enum template: mobile/android/openapi-templates/jvm-common/infrastructure/SerializerHelper.kt.mustache. Preserves unknown enum fallback and supports nullable enum fields independent of client construction order.' '- Release-safe generated Kotlin artifacts: mobile/android/phone/src/main/kotlin/io/medtracker/client' > "$android_root/OPENAPI_PROVENANCE.md"

begin
    for path in openapi.v1.yaml openapi-generator-config.yaml openapi-generator-release.ignore scripts/api-generator-input.fish openapi-templates/jvm-common/infrastructure/SerializerHelper.kt.mustache (find phone/src/main/kotlin/io/medtracker/client -type f | sort)
        shasum -a 256 "$path"
    end
end > "$android_root/import-manifest.sha256"
