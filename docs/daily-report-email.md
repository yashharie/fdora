# Daily report email delivery — implementation notes

## Queue foundation

Migration `0008_email_delivery_queue.sql` adds:

- Owner-configurable delivery enablement, recipient and local send time, using `Asia/Colombo`.
- A durable daily-report job queue with one job per business date and recipient.
- SMTP server host, port, username, sender address and TLS mode in migration `0009_email_smtp_configuration.sql`.
- SMTP passwords remain excluded from PostgreSQL and must be stored in Windows Credential Manager.
- Pending, processing, sent and failed states.
- Attempt counters, retry scheduling, processing leases and last-error storage.
- A unique constraint to prevent duplicate daily report jobs for the same date and recipient.

The queue stores delivery metadata only. It does not store SMTP passwords or other mail credentials.

## Current status — delivery implemented

Scheduled daily report email delivery is implemented and operational:

- SMTP password storage in Windows Credential Manager (per Windows user), set from the Settings screen; never stored in PostgreSQL or sent to the API's HTTP surface.
- An authenticated **Send test email** action on the Settings screen, run through the bundled API's `--test-smtp` mode.
- Idempotent daily job creation using the Colombo business date, with catch-up for a missed send time (if the local time is before today's send time, the target is the previous business date).
- Job claiming with `FOR UPDATE SKIP LOCKED` and a 15-minute processing lease; stale `processing` jobs are automatically returned to `pending`.
- Native XLSX workbook generation (Summary, Daily Sales, Payments, Service, Expenses and Cash Closing sheets) and a PDF summary generated from the Windows font library when available.
- Delivery with bounded exponential backoff (2–32 minutes per attempt, up to 6 attempts, then dormant for 30 days) and a redacted `last_error` that never contains the SMTP password.
- Two delivery entry points sharing the same queue: an in-process scheduler in the API (runs while the desktop is open) and `fdora-api.exe --email-worker` single-pass mode. The desktop's `--run-email-worker` CLI reads both credentials from Windows Credential Manager and runs the worker, and `scripts/register-email-task.ps1` registers the "F DORA Email Delivery" scheduled task (every 15 minutes) so reports also send while the window is closed.

Remaining verification before live use: run the scheduled task on the target machine, confirm a real delivery to the configured mailbox, and exercise the app-closed and offline-resume scenarios.

If the computer is powered off at the scheduled time, the worker can only send the queued report after Windows starts again and network access is available.
