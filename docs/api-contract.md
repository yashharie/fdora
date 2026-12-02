# Local API Contract

The Rust API listens on `127.0.0.1:8787` by default. The API is loopback-only until LAN authentication, authorization and deployment security have been reviewed.

## Health

- `GET /health/live` — process liveness.
- `GET /health/ready` — database connectivity.

## Authentication

All authentication endpoints use JSON. Except for setup-status, initialize, login and recovery, API requests require an `Authorization: Bearer <access_token>` header.

### `GET /api/v1/auth/setup-status`

Returns whether an Owner account has been initialized:

```json
{ "initialized": false }
```

### `POST /api/v1/auth/initialize`

One-time first-run setup. Request:

```json
{ "recovery_email": "owner@example.com" }
```

The API creates the sole Owner account with username `owner`, a cryptographically random temporary password, and a unique recovery key. The response contains the temporary password and recovery key exactly once. Save both securely; store the recovery key offline. The endpoint returns HTTP 409 after an Owner already exists. The owner must change the temporary password after login before accessing catalog data.

Do not expose this endpoint to a public network. The current API binds to loopback by default.

### `POST /api/v1/auth/login`

Request:

```json
{ "username": "owner", "password": "<temporary-password>" }
```

Returns a random bearer token, user identity, role, and `must_change_password`. Sessions expire after 12 hours. Store the token in the desktop application's protected session storage, not local storage or logs.

### `POST /api/v1/auth/change-password`

Requires a bearer token. Request:

```json
{ "current_password": "<current-password>", "new_password": "<new-password>" }
```

New passwords must be 12–128 characters. Changing the password revokes all active sessions; the user must log in again.

### `POST /api/v1/auth/recover`

Offline recovery using the one-time recovery key:

```json
{
  "username": "owner",
  "recovery_key": "<recovery-key>",
  "new_password": "<new-password>"
}
```

A successful recovery consumes the recovery key and revokes all active sessions. Recovery-key rotation and secure re-issuance still need to be implemented before production use.

**Email recovery status:** The recovery email is recorded during setup, and the database is prepared for expiring email recovery tokens. Sending verification emails and completing email-based resets require the email-delivery service and are not implemented yet. Do not treat email recovery as available until that integration is completed and tested.

## Catalog

The following routes require a valid bearer token and reject sessions that have not completed the mandatory first-login password change:

- `GET /api/v1/categories`
- `GET /api/v1/products`
- `GET /api/v1/tables`

Product prices are serialized as decimal strings. Table occupancy is true while an order is in `open`, `submitted`, `preparing`, `ready`, or `served` state.

## Security notes and remaining work

- Keep the API bound to `127.0.0.1`; do not expose it to the LAN yet.
- Passwords use Argon2id hashing; session and recovery tokens are stored as SHA-256 hashes.
- Access tokens are bearer credentials. The desktop client must keep them in OS-protected storage and must never log them.
- Login attempts are temporarily locked for 15 minutes after five consecutive failures. Email verification delivery, recovery-key rotation, logout, and role-based authorization still need to be completed before production/LAN deployment.
- First-run initialization is intended to be called only by the local installer/desktop setup flow. A production installer should ensure the API is not remotely reachable during bootstrap.
- These endpoints have not yet been compiled or integration-tested against a running PostgreSQL instance.


## Owner administration and usage tracking

These endpoints require a valid bearer token belonging to the Owner. They reject sessions that have not completed the mandatory first-login password change.

### `GET /api/v1/admin/overview`

Returns staff-account totals by status and role, plus this installation's anonymous identifier and registry state. Example:

```json
{
  "total_users": 4,
  "active_users": 4,
  "disabled_users": 0,
  "owner_count": 1,
  "cashier_count": 2,
  "waiter_count": 1,
  "installation_id": "00000000-0000-0000-0000-000000000000",
  "registry_enabled": false,
  "registered_at": null
}
```

The values above are illustrative, not live data. The API returns the UUID generated for the current installation.

### `GET /api/v1/admin/users`

Returns staff accounts with role, active status, account creation time and most recent successful login time. Password hashes, recovery keys and session tokens are never returned.

### Restaurant installation counting

Migration `0003_usage_tracking.sql` creates one stable anonymous installation UUID per local database. Registry sharing is disabled by default. A central registry service is still required to count installations across different restaurants; it has not been deployed or connected yet. Until that exists and the Owner explicitly enables registration, F DORA does not transmit the installation ID or staff information outside the restaurant computer.

## Tracking limitations

- Staff totals and last-login timestamps are local database information.
- Owner-only overview, staff-list, staff-create, staff-update/disable/reactivate, password-reset, and audit-history API endpoints are implemented. The desktop UI now consumes these endpoints for staff listing, creation, editing, account activation/deactivation, temporary password reset, and audit history. End-to-end tests against PostgreSQL are still pending.
- Global restaurant-installation totals are not available until the separate central registry service is implemented and deployed.
- The new migration and API changes have not yet been run against PostgreSQL or compiled/tested.


### `POST /api/v1/admin/users`

Owner-only staff account creation. Request:

```json
{
  "display_name": "Cashier One",
  "username": "cashier01",
  "role": "cashier"
}
```

Only `cashier` and `waiter` roles can be created through this endpoint. Usernames are normalized to lowercase and may contain letters, numbers, dots, underscores and hyphens. The API generates a random temporary password, hashes it with Argon2id, marks the account as requiring a password change, and returns the temporary password once. The creating Owner is recorded in `created_by`.

### `PATCH /api/v1/admin/users/:user_id`

Owner-only account update. Send one or more of:

```json
{
  "display_name": "Cashier One",
  "role": "waiter",
  "is_active": false
}
```

All fields are optional, but at least one must be supplied. Allowed roles are `cashier` and `waiter`. Owner accounts cannot be modified through this endpoint, and the current Owner cannot disable their own account. Disabling an account prevents new logins and invalidates its access on the next authenticated request.

### `GET /api/v1/admin/audit-logs`

Returns the latest 100 audit events, including actor, action, affected entity, details and timestamp. Staff creation and updates are recorded in the same database transaction as the change.

**Staff-management UI status:** The Owner dashboard includes a connected staff-management screen and one-time temporary-password display. End-to-end tests against PostgreSQL are still pending.


### `POST /api/v1/admin/users/:user_id/reset-password`

Owner-only reset for an active Cashier or Waiter account. No request body is required. The API generates a new random temporary password, marks the account as requiring a password change, revokes all of the user's active sessions, and returns the temporary password once. Owner accounts cannot be reset through this staff endpoint. The reset is recorded in the audit log.

Disabling a staff account also revokes all active sessions in the same database transaction, so re-enabling the account does not restore old sessions.


## Desktop staff administration

After the Owner signs in, the Staff & Usage workspace calls the Owner-only endpoints above using the in-memory bearer token. The screen displays staff totals, account status, last login, account creation time, and the latest 100 audit entries. Owners can create Cashier/Waiter accounts, update display names and roles, disable/reactivate staff, and reset active staff passwords. Generated temporary passwords are displayed once in the desktop UI and must be changed by the staff member at first sign-in. The UI hides staff administration from non-Owner roles; the API independently enforces Owner authorization.

The current desktop client keeps the access token in application memory and clears it on sign-out. It does not yet use OS-protected token storage or implement a server-side logout endpoint. The Tauri desktop shell now starts the bundled local API executable when `DATABASE_URL` is present, waits for `GET /health/ready`, and terminates the child process when the desktop exits. PostgreSQL provisioning and secure delivery of `DATABASE_URL` to the desktop process are still pending; see `docs/desktop-api-lifecycle.md`.
