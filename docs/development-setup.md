# Development Setup

## Prerequisites

- Windows 10/11
- Node.js LTS and npm
- Rust stable toolchain
- Microsoft C++ Build Tools and WebView2 Runtime (Tauri Windows prerequisites)
- PostgreSQL 16 or newer for API development

The customer installer is intended to bundle/configure runtime components. These developer prerequisites are only for building the source code.

## Frontend

From the repository root:

```powershell
npm install
npm run dev
```

Open the Vite URL shown in the terminal (normally http://localhost:1420).

## Desktop shell

```powershell
npm run tauri dev
```

Build the Windows installer:

```powershell
npm run tauri build
```

The installer output is generated under src-tauri/target/release/bundle/.

## Rust API

1. Install PostgreSQL and create a development database and least-privilege application role.
2. Copy services/api/.env.example to services/api/.env and update DATABASE_URL.
3. From services/api run:

```powershell
cargo run
```

The API runs on 127.0.0.1:8787 by default. It applies versioned SQLx migrations at startup. Check:

- GET /health/live
- GET /health/ready\n- GET /api/v1/categories\n- GET /api/v1/products\n- GET /api/v1/tables

The catalog endpoints are currently read-only and unauthenticated. Do not change FDORA_API_HOST to 0.0.0.0 for LAN access until authentication, role-based authorization and network security have been implemented and tested. See [the initial API contract](api-contract.md) for response details.

## Current limitations

The current desktop UI is an early dashboard shell. POS transactions, login, printer integration, background email scheduling, installer-managed PostgreSQL setup and waiter-tablet access are not implemented yet. Do not use this preview for live restaurant transactions.

## API smoke test

After PostgreSQL is running and the API has started, open a second PowerShell window at the repository root and run:

```powershell
.\scripts\smoke-test-api.ps1
```

To test a different local API URL:

```powershell
.\scripts\smoke-test-api.ps1 -BaseUrl "http://127.0.0.1:8787"
```

The script checks API liveness, database readiness, and the response shape of the category, product and table endpoints. It does not insert or modify restaurant data.
