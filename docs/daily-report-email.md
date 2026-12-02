# Daily report email delivery — implementation notes

## Queue foundation

Migration `0008_email_delivery_queue.sql` adds:

- Owner-configurable delivery enablement, recipient and local send time, using `Asia/Colombo`.
- A durable daily-report job queue with one job per business date and recipient.
- Pending, processing, sent and failed states.
- Attempt counters, retry scheduling, processing leases and last-error storage.
- A unique constraint to prevent duplicate daily report jobs for the same date and recipient.

The queue stores delivery metadata only. It does not store SMTP passwords or other mail credentials.

## Important current status

This migration is the database foundation only. Scheduled job creation, a Windows background delivery worker, SMTP configuration/testing, attachment generation and retry execution are not yet operational. The Settings screen must not claim email delivery is enabled until those pieces are implemented and tested.

## Required next implementation steps

1. Add Owner-only APIs to read and update the email schedule and recipient.
2. Store SMTP credentials in Windows Credential Manager (not PostgreSQL, logs, or plain-text config files).
3. Add a Windows background worker or Scheduled Task that can run independently of the F DORA window.
4. Generate a daily report job idempotently using the Colombo business date.
5. Claim jobs with row locking and a lease; recover stale processing jobs after worker interruption.
6. Send the report with PDF and native XLSX attachments.
7. Retry transient SMTP/network failures with bounded exponential backoff and retain a safe, redacted error.
8. Add a Settings UI for SMTP test, recipient, send time, enable/disable and recent delivery history.
9. Test app-closed, internet-disconnected, PC-restart, duplicate scheduler invocation and SMTP outage scenarios.

If the computer is powered off at the scheduled time, the worker can only send the queued report after Windows starts again and network access is available.
