# F DORA — Restaurant Billing & Management System

An offline-first Windows point-of-sale (POS) application for restaurant operations. F DORA is designed to launch on one computer and support future waiter tablets over the restaurant's local network.

> **Project status:** Development preview. Core POS, billing, staff, expenses, cash closing, reports, restaurant settings and manual database backup/recovery workflows are implemented. Hardware, full restore drills, Windows installer and end-to-end validation remain pending. Do not use for live service until those checks are completed.

## Goals

- Dine-in and takeaway order entry with table and active-order management.
- Initial and additional kitchen tickets for new order items.
- Cash billing with a bill preview, full-payment validation, change calculation and itemized receipt.
- Product and category management (no ingredient-level inventory).
- Expense recording, cash closing and financial reports.
- Date-filtered sales and expense reports with CSV, native `.xlsx` workbook export, print-to-PDF, and scheduled daily email delivery with XLSX/PDF attachments (real-mailbox verification on the target machine pending).
- Offline operation for core POS workflows.
- Owner-triggered PostgreSQL backups with SHA-256 sidecars, checksum-aware archive verification, guarded restore script, audit history and recovery guidance.
- A guided Windows installer.
- Future waiter-tablet ordering over the restaurant LAN.

## Technology

| Layer | Technology |
| --- | --- |
| Desktop shell | Tauri 2 |
| Frontend | React, TypeScript, Vite |
| Backend/API | Rust, Axum |
| Database | PostgreSQL |
| Communication | Local HTTP/REST API |
| Printing | Windows printer integration and ESC/POS where supported |
| Reports | Date-filtered JSON analytics, Excel-compatible CSV, print-to-PDF |
| Distribution | Windows NSIS installer |

PostgreSQL will run locally for the initial single-computer deployment. The API binds to `127.0.0.1` by default. Internet access is not required for local billing or LAN ordering.

## Authentication and staff

- No public registration or sign-up screen.
- First-run setup creates one Owner account with a unique temporary password and one-time offline recovery key.
- The Owner must change the temporary password before accessing catalog data.
- Passwords are hashed with Argon2id; bearer sessions and recovery keys are stored as hashes.
- Repeated failed login attempts trigger a temporary account lockout.
- Owner-only staff administration supports Cashier/Waiter creation, editing, disable/reactivate, password reset and audit history.
- Email-based account recovery is not implemented yet; the offline recovery key is the recovery path. OS-protected access-token storage is implemented via Windows Credential Manager.

## Desktop API lifecycle

The Tauri shell now has a managed API process lifecycle. In release builds it looks for the bundled `fdora-api.exe`, starts it on loopback, waits for the database readiness endpoint, and stops the child process when the desktop exits. For development, `FDORA_API_EXECUTABLE` can point to a locally built API executable.

The desktop reads the local PostgreSQL connection string from Windows Credential Manager and passes it to the API process at startup. Owner-triggered database backups use the running API connection and write custom-format archives to `Documents/F DORA Backups`. The setup helper creates a dedicated `fdora_app` role and a new `fdora` database on an existing local PostgreSQL service. It stops if the target database or role already exists, and it refuses to guess when multiple PostgreSQL services are installed. PostgreSQL itself is not installed automatically yet. See [docs/postgresql-setup.md](docs/postgresql-setup.md), [docs/desktop-api-lifecycle.md](docs/desktop-api-lifecycle.md), and [docs/backup-and-recovery.md](docs/backup-and-recovery.md).

## Main workflows planned

1. Dashboard
2. POS — dine-in and takeaway
3. Table management
4. Orders and kitchen tickets
5. Products and categories
6. Bills, payments, history, cancellations and reprints
7. Expense categories, recording, history and Owner-only cancellation
8. Daily cash register opening, cash sales/expense tracking and audited closing with variance
9. Daily, monthly and custom financial reports
10. Scheduled email notifications
11. User roles and permissions
12. Restaurant profile settings, database backups and recovery

## Offline behavior

- Billing, order entry, printing and local reports are intended to work without internet.
- Email delivery requires internet. Failed or offline sends will be queued for retry.
- Waiter tablets require the host computer to be running and the restaurant LAN to be available.
- Sending scheduled emails while the desktop window is closed requires a Windows background component or scheduled task. If the PC is powered off at the scheduled time, delivery can resume only after it starts again.

## Development

Install Node.js and Rust on a Windows development machine. PostgreSQL must be installed locally for now. Run `scripts/setup-postgresql.ps1` after building the desktop app to configure the database and save its credential in Windows Credential Manager. Build the Windows installer with `./scripts/build-windows.ps1`; this generates the branded `.ico` asset before compiling Tauri.

```powershell
npm install
cargo build --release --manifest-path services/api/Cargo.toml
npm run tauri dev
```

For development, set `DATABASE_URL` and optionally `FDORA_API_EXECUTABLE` before starting Tauri; this environment override is intended for development only. For normal Windows use, run the PostgreSQL setup helper once. Never commit credentials.

## Development principles

- Use focused commits with conventional messages: `feat:`, `fix:`, `docs:`, `test:`, `chore:`.
- Keep business rules and validation in the backend.
- Use versioned database migrations.
- Save transactions before printing; support safe reprints.
- Preserve historical item prices when product prices change.
- Audit sensitive actions such as voids, refunds, discounts and cash variances.
- Test on the target Windows machine and actual receipt printer before release.

## Current status

The latest report-export change adds a native Excel workbook with separate Summary, Daily Sales, Payments, Service, Expenses and Cash Closing sheets. A stray text artifact in the export button row was fixed; the frontend build, Rust API check, Windows desktop compile check and PostgreSQL migration check all pass in CI (run for commit `c7626cc`).

The scheduled daily-report email delivery and OS-protected token storage work has since been implemented (see docs/daily-report-email.md); its CI verification is the run for the commit that introduced it.

| Area | Status |
| --- | --- |
| Requirements and initial architecture | Documented |
| Desktop shell and frontend | Authentication, staff, catalog, POS, orders, billing, expense, cash closing, reports and live dashboard screens implemented; end-to-end testing pending |
| Rust API | Authentication, POS, billing, expenses, cash sessions, reports, owner-managed restaurant profile, verified PostgreSQL backups and system diagnostics implemented; integration testing continues |
| Desktop API lifecycle | Process launch, readiness wait, and shutdown handling implemented; Windows runtime verification pending |
| PostgreSQL schema | Migrations added and applied successfully in the PostgreSQL 17 CI integration job |
| POS and order workflows | Initial dine-in/takeaway ordering, table management and additional kitchen tickets implemented; end-to-end testing pending |
| Expense management | Category setup, cash/card/bank/other expense recording, optional receipt reference, date/search history and Owner-only reason-based cancellation with audit trail implemented; cash expenses are attached to the active register |
| Cash register and daily closing | Opening float, session-linked cash sales and cash expenses, expected cash, actual count, variance, one session per Sri Lanka business date and audit trail implemented; migration CI passed, physical drawer testing pending |
| Billing and cash payments | Bill preview, cash-only full payment, change calculation, transactional order closure, searchable paid-bill history and historical receipt retrieval/reprinting UI implemented; hardware printer testing pending |
| Reports and analytics | Date-filtered paid sales, daily totals, payment/service breakdowns, active expense categories, cash-session closing history, CSV, native `.xlsx` workbook export and print-to-PDF implemented; scheduled email delivery implemented (queue, SMTP worker, attachments, retries, background task), live mailbox verification pending |
| Settings and backup | Owner-managed restaurant profile used on printed receipts, on-demand PostgreSQL custom-format backup with archive verification, owner-only diagnostics and guarded restore script with pre-restore safety backup implemented; actual Windows backup/restore drill pending |
| OS-protected token storage | Implemented: the login session token is saved in Windows Credential Manager, restored on app start and cleared on sign-out and password change |
| PostgreSQL database provisioning | Setup script for an existing local PostgreSQL service; Windows Credential Manager integration added |
| Guided PostgreSQL installation | Not started; EDB installer integration and secure unattended setup are being evaluated |
| Windows installer validation | Build pipeline and icon generation added; Windows compile CI is being rechecked |

## License

No license has been selected. All rights remain with the repository owner unless a license is added.
