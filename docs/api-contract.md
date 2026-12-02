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
