# NHS dm+d and Medication Lookup

MedTracker uses the NHS Dictionary of Medicines and Devices (dm+d) as its main
UK medication catalogue. It combines dm+d with local barcode records, curated
fallbacks, and Open Food Facts supplement data.

## Catalogue and upload requirements

MedTracker searches local NHS release records, custom CSV
products, cached products and the curated catalogue. The scanner and Medicine
Finder can also query Open Food Facts for an exact barcode. The platform
medicine settings list Open Food Facts after the local sources by default.
This lookup returns dietary supplements and sends only the public product code.

Accounts with an active platform administrator record can open
**Administration → NHS dm+d** to upload releases. See
[Platform administrators](user-management.md#platform-administrators) for
how to obtain that role.
Configure the same
private object store for the web process and worker:

| Variable                | Purpose                                                      |
|-------------------------|--------------------------------------------------------------|
| `S3_ENDPOINT`           | S3-compatible endpoint, including a RustFS endpoint          |
| `S3_BUCKET`             | Existing private bucket for uploaded archives                |
| `AWS_ACCESS_KEY_ID`     | Storage credential with object read, write and delete access |
| `AWS_SECRET_ACCESS_KEY` | Matching storage secret                                      |
| `AWS_REGION`            | Storage region; defaults to `us-east-1`                      |

Keep credentials outside the repository. Run `task worker` with the same database
and storage configuration as the web application. This starts the PostgreSQL
queue worker and the configured scheduler. The upload is read back and checked
before its import ID is queued, so queued work survives an application restart.

The scheduler checks imports every five minutes. A run with no progress for
30 minutes becomes failed. Failed imports do not restart automatically; review
the error and upload the release again. Archive deletion is retried separately.
Only one import can be active at a time.

Archives are limited to 500 MiB, with at most 200 extracted entries, 150 MiB per
entry and 500 MiB total extracted bytes. Traversal paths and symbolic links are
rejected. The page retains status and counters after the archive is removed.
These local migration capabilities do not authorise production cutover.

## What dm+d provides

dm+d assigns SNOMED CT identifiers to medicines and packs used in the UK. The imported release includes:

- virtual medicinal products (VMP);
- actual medicinal products (AMP); and
- actual medicinal product packs (AMPP).

Imported release data adds GTIN barcode mappings and trade-family information.
Every search result identifies its source and product. Depending on that source,
it can also include package details, trade-family data, match reasons, product
guidance links, directions, or warnings.

dm+d is a product catalogue. It is not a drug-interaction checker and does not
replace prescribing guidance.

## Lookup sources

Medicine Finder searches imported NHS dm+d records, custom CSV products,
cached products, and the curated catalogue according to the installation's
source settings. For an exact barcode, the scanner and Medicine Finder can
also look up supplements in Open Food Facts. To configure that external
service, see [Optional integrations](operations/optional-integrations.md).

## Import NHS release data

Open **Administration → NHS dm+d** and upload the NHSBSA release ZIP.
MedTracker stores the archive, queues the import,
shows progress and record counts, and removes the archive when the run ends.

For cluster setup and worker checks, see
[Import an NHS dm+d release](kubernetes-nhs-dmd-import.md).

## Verify the integration

1. Search for a known generic medicine and confirm a VMP result.
2. Search for a known branded product and confirm an AMP or AMPP result.
3. Enter a GTIN from the imported release and confirm the expected pack.
4. Try an exact supplement barcode and identify its source before saving it.
5. Confirm that failed external lookups do not expose credentials in logs.

Verify against the configured object store and enabled lookup sources on
your own installation.

## Measure local release imports

Loco emits `nhs_dmd_import_timing` tracing events with numeric `run_id` and
`duration_ms`, plus `phase` and `outcome`. Phases cover extraction, counting,
AMPP, supplementary and GTIN parsing, persistence and commit. `total` measures
the core import from archive extraction through commit and temporary-directory
cleanup. It excludes queue delay, upload, archive retrieval and worker cleanup.
Early returns emit a failure outcome for the active phase and core total.

## Product guidance and interactions

Some source records include patient-information or product-characteristic
links. Their presence depends on the returned product data.

MedTracker does not provide a drug-interaction database. Any future interaction
feature needs a separately licensed and clinically governed source. SNOMED CT
or dm+d identifiers can link the selected medication to that source.
