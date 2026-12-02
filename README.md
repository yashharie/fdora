# F DORA — Restaurant Billing & Management System

An offline-first Windows point-of-sale (POS) application for restaurant operations. F DORA is designed to launch on one computer and support future waiter tablets over the restaurant's local network.

> **Project status:** Initial repository scaffold and early API development. Most restaurant workflows are still planned and are not ready for live use.

## Goals

- Simple dine-in and takeaway billing.
- Table, order and kitchen-ticket management.
- Customer receipts, payments and bill history.
- Product and category management (no ingredient-level inventory).
- Expense recording, cash closing and financial reports.
- Daily PDF/Excel reports with configurable email delivery.
- Offline operation for core POS workflows.
- Backups, audit history, error logging and recovery.
- A guided Windows installer.
- Future waiter-tablet ordering over the local network.

## Planned technology

| Layer | Technology |
| --- | --- |
| Desktop shell | Tauri 2 |
| Frontend | React, TypeScript, Vite |
| Backend/API | Rust |
| Database | PostgreSQL |
| Communication | Local HTTP/REST API |
| Printing | Windows printer integration and ESC/POS where supported |
| Reports | PDF and Excel |
| Distribution | Windows installer |

PostgreSQL will run locally for the initial single-computer deployment. The API and database will be structured so additional devices can connect over the restaurant LAN later. Internet access is not required for local billing or LAN ordering.

## Planned modules

1. Dashboard
2. POS — dine-in and takeaway
3. Table management
4. Orders and kitchen tickets
5. Products and categories
6. Bills, payments, history, cancellations and reprints
7. Expenses
8. Cash closing
9. Daily, monthly and custom financial reports
10. Scheduled email notifications
11. User roles and permissions
12. Settings, backups and diagnostics

## Authentication design

- No public registration or sign-up screen.
- First-run setup creates one Owner account with a unique temporary password and one-time offline recovery key.
- The Owner must change the temporary password before accessing catalog data.
- Passwords are hashed with Argon2id; bearer sessions and recovery keys are stored as hashes.
- Repeated failed login attempts trigger a temporary account lockout.
- The recovery email is captured during setup. Email-based verification/reset is planned but not yet connected to the email delivery service; offline recovery-key reset is implemented in the API.
- The initial authentication API is implemented but has not yet been compiled or integration-tested. The desktop login/setup screens and OS-protected token storage are still pending.
- Owner-only staff overview/list/create/update/password-reset endpoints support staff account creation, role changes, disable/reactivate, forced password reset, last-login tracking and audit history. The interactive staff-management UI and end-to-end tests are pending.
- Each local database receives an anonymous installation UUID. It is not transmitted by default; cross-restaurant totals require a separate central registry service and explicit Owner opt-in.

## Main workflows

### Dine-in
1. Cashier opens a table and adds items.
2. Cashier prints a kitchen ticket.
3. Additional items can be added later; each additional ticket contains only newly added items.
4. The table remains occupied until full payment is completed.
5. Cashier records payment, prints the receipt and the table becomes available.

### Takeaway
1. Cashier creates a takeaway order; customer name and phone are optional.
2. Cashier prints the kitchen ticket.
3. Cashier records payment and prints the customer receipt.

### Future waiter tablets
Waiters can select a table, create or update its order, and submit it over the local network. In the planned initial workflow, the cashier remains responsible for billing and payment.

## Offline and connectivity behavior

- Billing, order entry, printing and local reports are intended to work without internet.
- Email delivery requires internet. Failed or offline sends will be queued for retry.
- Waiter tablets require the host computer to be running and the restaurant LAN to be available.
- Sending scheduled emails while the desktop window is closed requires a Windows background component or scheduled task. If the PC is powered off at the scheduled time, delivery can resume only after it starts again.

## Installation target

The intended customer experience is one guided Windows installer. It will install/configure F DORA and its required local components, including PostgreSQL, without requiring the customer to install programming languages or development tools. A printer driver may still be needed depending on the printer model.

## Development principles

- Use focused commits with conventional messages: `feat:`, `fix:`, `docs:`, `test:`, `chore:`.
- Keep business rules and validation in the backend.
- Use versioned database migrations.
- Save transactions before printing; support safe reprints.
- Preserve historical item prices when product prices change.
- Audit sensitive actions such as voids, refunds, discounts and cash variances.
- Never commit credentials or secrets.
- Test on the target Windows machine and actual receipt printer before release.

## Planned repository structure

```text
fdora/
├── apps/
│   └── desktop/       # Tauri + React desktop application
├── services/
│   └── api/           # Rust API and business logic
├── database/
│   └── migrations/    # PostgreSQL schema migrations
├── docs/              # Architecture and operations documentation
└── README.md
```

## Development status

| Area | Status |
| --- | --- |
| Requirements and initial architecture | Planned |
| Repository documentation | Started |
| Desktop application scaffold | Initial shell created; build not yet verified |
| Rust API | Health checks, first-run Owner setup, login sessions, password change/recovery, and authenticated read-only catalog endpoints added; build and integration tests pending |
| PostgreSQL schema and migrations | Initial schema and migration added; review and integration tests pending |
| Authentication | Initial API endpoints and database migration added; desktop screens, email recovery delivery, and production security review pending |
| Staff usage tracking | Owner-only summary/list/create/update and audit APIs added; interactive management UI and tests pending |
| Restaurant installation counting | Anonymous local installation ID and privacy-safe UI status added; central registry and opt-in registration not yet implemented |
| Catalog API | Authenticated read-only endpoints added; management operations pending |
| POS and order workflows | Not started |
| Printing | Not started |
| Reports and email delivery | Not started |
| API contract documentation | Initial endpoints documented |
| Windows installer | Not started |
| API smoke-test script | Added; execution pending |
| Automated and on-device testing | Not started |

## License

No license has been selected. All rights remain with the repository owner unless a license is added.
