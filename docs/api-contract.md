# Local API Contract (Initial)

The Rust API listens on `127.0.0.1:8787` by default. These initial endpoints are read-only and intended for the desktop application while authentication and write workflows are being developed.

## Health

### `GET /health/live`

Confirms that the API process is responding.

Example response:

```json
{ "status": "ok", "service": "fdora-api" }
```

### `GET /health/ready`

Checks database connectivity.

Example response:

```json
{ "status": "ready", "database": "connected" }
```

Returns HTTP 503 when the database check fails.

## Catalog

### `GET /api/v1/categories`

Returns active product categories ordered by `sort_order`, then name.

### `GET /api/v1/products`

Returns active products, including unavailable products so a future management screen can show their availability state. Prices are serialized as decimal strings to avoid floating-point currency conversion in the API response.

Example product:

```json
{
  "id": "00000000-0000-0000-0000-000000000000",
  "category_id": null,
  "category_name": null,
  "name": "Example item",
  "description": null,
  "current_price": "1250.00",
  "is_available": true
}
```

### `GET /api/v1/tables`

Returns active dining tables. `is_occupied` is true when the table has an order in an active service state: `open`, `submitted`, `preparing`, `ready`, or `served`. A completed or cancelled order does not keep a table occupied.

## Security boundary

- The default bind address is loopback (`127.0.0.1`); do not expose this API to the LAN yet.
- These catalog endpoints currently have no authentication. They are read-only, but should still be treated as development endpoints.
- Before LAN access or any write endpoints are enabled, implement authentication, role-based authorization, request validation, audit logging, and security tests.
- Do not place credentials or secrets in API responses or source control.

## Current scope

These endpoints are the first database-backed read operations, not a complete POS API. Product/category/table creation and editing, order transactions, payments, kitchen ticket operations, and printer workflows remain future work.
