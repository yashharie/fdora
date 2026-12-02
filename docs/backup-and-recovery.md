# F DORA Settings, Backup and Recovery

## Restaurant profile

Only the Owner can view or update the restaurant profile. The name, address, phone, email and receipt footer are returned with new payment receipts and historical receipt reprints. The values are stored in PostgreSQL and included in normal database backups.

## Create a backup

1. Sign in as Owner and open Settings.
2. Select Create database backup and confirm.
3. F DORA uses the local database connection already supplied to the API process. The database password is not displayed or written to the backup file name.
4. The API runs PostgreSQL `pg_dump` in custom archive format and verifies the archive with `pg_restore --list` before reporting success.
5. The archive is saved under `Documents/F DORA Backups` as `fdora-backup-<timestamp>.dump`. F DORA also writes a matching `.dump.sha256` sidecar containing the archive's SHA-256 digest and includes the digest in the backup result and audit event.

PostgreSQL command-line tools (`pg_dump` and `pg_restore`) must be installed. Backup archives are not encrypted and contain sensitive business records and authentication hashes. Restrict local access and protect off-device copies with encrypted storage. Keep another copy on an encrypted external drive or trusted encrypted cloud storage. A backup on the same computer does not protect against drive failure, theft, ransomware or fire.

## Verify a backup

Run from the repository folder:

```powershell
.\scripts\verify-backup.ps1 -BackupFile "$env:USERPROFILE\Documents\F DORA Backups\fdora-backup-<timestamp>.dump"
```

This verifies the SHA-256 sidecar when present, then checks whether PostgreSQL can read the archive index. Older backups without a sidecar can still be checked for archive readability, but their checksum cannot be verified. This is not a full restore drill and does not prove every row can be recovered.

## Restore a backup

Restore replaces the current contents of the local `fdora` database. Close F DORA first and ensure you have enough disk space. Use the same PostgreSQL major version or a compatible newer version, and run PowerShell as a database administrator if required.

```powershell
.\scripts\restore-postgresql.ps1 -BackupFile "$env:USERPROFILE\Documents\F DORA Backups\fdora-backup-<timestamp>.dump" -ConfirmRestore
```

The script:

- Requires the explicit `-ConfirmRestore` switch.
- Checks that the selected file is a custom-format `.dump` archive.
- Verifies its SHA-256 sidecar before making any destructive change when the sidecar exists; a mismatch cancels restore. Legacy archives without a sidecar receive a warning and still undergo PostgreSQL archive validation.
- Prompts for the local PostgreSQL administrator password using a secure prompt.
- Creates a separate safety backup of the current `fdora` database before changing it.
- Terminates existing connections to `fdora` and restores with `pg_restore --clean --if-exists --no-owner --no-acl --exit-on-error --role fdora_app`, so restored database objects belong to the F DORA application role.

If restore fails, do not reopen F DORA for trading. Review the error and the safety backup in `Documents/F DORA Backups`; an administrator may need to restore that safety archive.

After a successful restore, reopen F DORA and verify Owner login, products, categories, tables, paid bills, expenses, cash sessions and reports before using it for service. If the restored database is from an earlier F DORA release, let the API startup migration process complete and verify the data before continuing.

## Current limitations

- Backups are manually triggered from the Owner Settings screen; scheduled automatic backups are not yet configured.
- Restore is a guarded PowerShell recovery procedure, not an in-app one-click operation.
- A successful archive-index check is not a substitute for periodic full restore drills.
- Receipt printing must still be tested with the restaurant's actual printer.