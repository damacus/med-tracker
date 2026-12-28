# Native mobile workspace

MedTracker uses [Rust and Loco](../docs/design.md#accepted-rust-direction)
for the backend at the repository root. Native clients live under `mobile/`.
Keep build output, caches, local SDK paths and test results out of Git.

## Android and Wear OS

Open [mobile/android](android/) in Android Studio. The Gradle project contains
the phone app, the Wear OS companion and their shared protocol. The companion
gets its connection status from the phone and stores no backend credentials.

Run these commands from the repository root.

| Command | Purpose |
| --- | --- |
| `task android:projects` | List the Gradle modules. |
| `task android:ci` | Run Android tests, lint, builds, release checks and API verification. |

The paired phone and watch smoke test runs separately. See the
[Android guide](android/README.md) for emulator setup and serial selection.

## API contract

The backend publishes the [OpenAPI v1 contract](../docs/api/openapi.v1.yaml).
Android builds use a checked-in copy. Run `task android:api:check` to check
the generated client against that pin. To adopt a new contract, run
`task android:api:update` and review the provenance, checksum and generated
client changes together.

## iOS

The iOS project has yet to be imported into `mobile/ios`. Before importing,
verify that the source checkout is clean, its commit is pushed and native
checks pass. Preserve the full Git history and the Forgejo repository.
Keep integration changes separate from the import.

[Issue #2039](https://github.com/damacus/med-tracker/issues/2039) tracks the
iOS import and paired Android emulator verification.
