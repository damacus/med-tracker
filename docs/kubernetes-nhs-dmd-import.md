# Import an NHS dm+d release on Kubernetes

Use the running application's administration page to upload the original
NHSBSA dm+d release ZIP. It must be no larger than 500 MB and contain the
AMPP and GTIN release files. The [NHS dm+d integration
guide](nhs-dmd-integration.md) explains the data requirements.

## Before uploading

- Configure private object storage for dm+d archives using the
  [integration settings](operations/optional-integrations.md).
- Run the web service and worker with the same storage configuration. Keep
  the scheduler running so it can recover interrupted imports.
- Allow the ZIP size through your ingress or Gateway. Sign in as a system
  administrator using the public HTTPS origin.

## Upload and verify

1. Open **Administration** → **NHS dm+d**.
2. Select the ZIP as **Release archive**, then select **Import release**.
3. Follow the live import status on the page. Wait for
   any active import to finish before uploading another release.
4. Check the completed entry in **Import history** and review the new,
   updated, unchanged and skipped counts.
5. Scan or enter a known GTIN and confirm it resolves to the expected product.
   Record the release identifier and outcome in the operator evidence.

If the import fails, use its reference to find the corresponding
[application logs or traces](operations/application-observability.md).
The current application supports browser upload and background processing.
An operator who cannot access the administration page needs to restore that
access before starting an import.
