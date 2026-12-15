# Home-Ops object storage handoff

For a fresh installation, configure the private S3-compatible stores that
the deployment uses. Avatars and NHS dm+d upload archives have separate
configuration. Supply each store only to the processes that need it.

- **Avatars:** set `ACTIVE_STORAGE_S3_ENDPOINT`, `ACTIVE_STORAGE_S3_BUCKET`,
  `ACTIVE_STORAGE_S3_REGION`, `ACTIVE_STORAGE_S3_ACCESS_KEY_ID` and
  `ACTIVE_STORAGE_S3_SECRET_ACCESS_KEY`. `ACTIVE_STORAGE_S3_FORCE_PATH_STYLE`
  defaults to `true`.
- **NHS dm+d archives:** use the settings in the
  [NHS dm+d guide](../nhs-dmd-integration.md) on the web and worker processes.

Use a deployment secret store. Give each credential access only to the bucket
it needs and keep isolated test storage separate from production. Record the
deployed image and bucket recovery references in your
[backup and restore procedure](upload-storage-backup-and-restore.md).

The current application has no supported Disk-to-S3 mirror or storage
cutover command. Plan and approve any move of existing objects at the
deployment level, then rehearse recovery against the destination before a
live change.
