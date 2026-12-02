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

## Important current status

The database now stores SMTP connection metadata (host, port, username, sender address and TLS mode), and the Owner Settings screen can edit those values. It does not store or accept an SMTP password. Scheduled job creation, secure password setup in Windows Credential Manager, SMTP connection testing, a Windows background delivery worker, attachment generation and retry execution are not yet operational. The Settings screen explicitly warns that delivery is not live.

## Required next implementation steps

1. Store SMTP credentials in Windows Credential Manager (not PostgreSQL, logs, or plain-text config files), with a safe setup flow.
2. Add an authenticated SMTP connection test and clear configuration status.
3. Add a Windows background worker or Scheduled Task that can run independently of the F DORA window.
4. Generate a daily report job idempotently using the Colombo business date.
5. Claim jobs with row locking and a lease; recover stale processing jobs after worker interruption.
6. Generate and send PDF and native XLSX report attachments.
7. Retry transient SMTP/network failures with bounded exponential backoff and retain a safe, redacted error.
8. Test app-closed, internet-disconnected, PC-restart, duplicate scheduler invocation and SMTP outage scenarios.

If the computer is powered off at the scheduled time, the worker can only send the queued report after Windows starts again and network access is available.
