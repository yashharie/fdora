# Desktop API process lifecycle

The Tauri desktop shell can manage the local Axum API process. This keeps the API out of the user's manual startup steps and ensures the child process is stopped when F DORA exits.

## Startup behavior

1. The desktop shell looks for the API executable in this order:
   - The file path in `FDORA_API_EXECUTABLE` (useful for development).
   - `fdora-api.exe` in Tauri's bundled resource directory (release installer).
2. On Windows, it reads the connection string from the current user's Windows Credential Manager (`F DORA` / `postgresql-connection`). A development-only `DATABASE_URL` environment variable overrides this entry. See `docs/postgresql-setup.md` for initial provisioning.
3. The API is launched with `FDORA_API_HOST=127.0.0.1` and `FDORA_API_PORT=8787`.
4. The desktop waits up to 20 seconds for `GET /health/ready`, which verifies the database connection. If startup fails, the desktop remains open and writes a diagnostic to stderr; the API child is terminated.
5. On normal application exit, the desktop terminates and waits for its API child process.

The API remains loopback-only. Do not change the host to `0.0.0.0` until LAN authentication, authorization, firewall behavior and deployment security have been reviewed.

## Build the Windows API executable

Run from the repository root in a Windows development environment:

```powershell
cargo build --release --manifest-path services/api/Cargo.toml
```

The resulting executable is:

```text
services/api/target/release/fdora-api.exe
```

Tauri's NSIS bundle configuration includes that executable as the resource `fdora-api.exe`. Build the API before running the Tauri release build:

```powershell
npm install
npm run tauri build
```

For local development, set the executable path and database connection in the environment before launching the desktop app:

```powershell
$env:FDORA_API_EXECUTABLE = (Resolve-Path "services/api/target/release/fdora-api.exe").Path
$env:DATABASE_URL = "postgres://fdora_app:YOUR_LOCAL_PASSWORD@127.0.0.1:5432/fdora"
npm run tauri dev
```

Do not commit a real `.env` file or share database credentials.

## Current limitations

- PostgreSQL installation is not automated. `scripts/setup-postgresql.ps1` configures an existing local PostgreSQL service and stores the connection string in Windows Credential Manager.
- When the credential is absent or the API executable is missing, the desktop opens without starting the API. Authentication screens will therefore be unable to reach the API until configuration is completed.
- Startup diagnostics currently go to the desktop process stderr; a persistent diagnostics/log viewer is still required.
- The API is bundled into the installer, but the PostgreSQL runtime is not bundled yet.
- API startup and shutdown need verification on a real Windows machine, including forced app termination and installer upgrade scenarios.
