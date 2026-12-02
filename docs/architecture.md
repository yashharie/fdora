# F DORA Architecture

## Deployment shape

### Initial release: one Windows computer

- Tauri desktop shell hosts the React interface.
- A local Rust API owns validation and business rules.
- PostgreSQL runs on the same computer.
- The API binds to loopback by default; it must not be exposed to the LAN until authentication and authorization are implemented.
- Printing is performed through the Windows print subsystem and supported ESC/POS devices.

### Future release: waiter tablets

- The main POS computer becomes the local host.
- Waiter tablets connect to the Rust API over the restaurant's trusted LAN.
- The API can bind to the LAN only after authentication, role permissions, request validation, TLS/network policy decisions and security testing are complete.
- Cashier-only actions (discount approval, payment, bill cancellation and cash closing) remain permission-controlled.

## Important operational decisions

- Core POS functions must not depend on cloud services.
- PostgreSQL data must live outside the application installation directory.
- Database migrations must be versioned and run before the API accepts requests.
- Backups must be automated, retained safely and periodically restore-tested.
- Orders and bills must use database transactions for state changes.
- Printing happens after the business transaction commits; a printer failure must not lose the order or bill.
- Email reports are generated locally and queued until internet connectivity is available.
- A Windows background worker or scheduled task is required for scheduled email delivery while the UI is closed.

## Security requirements before production

- Passwords must be stored using a modern password hashing algorithm (Argon2id preferred).
- No default production credentials or committed secrets.
- Restrict API binding to loopback until authentication is complete.
- Add role-based authorization on every protected API operation.
- Validate all monetary values and enforce database constraints.
- Audit voids, refunds, discounts, expense cancellation and cash variance.
- Use least-privilege PostgreSQL roles and protect backup files.
