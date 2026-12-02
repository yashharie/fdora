# Local PostgreSQL provisioning

This stage configures an already-installed PostgreSQL Windows service for F DORA. It creates a dedicated least-privilege application login, creates a new, empty `fdora` database, and stores the generated application connection string in the current Windows user's Credential Manager.

## Before running setup

- Install PostgreSQL for Windows, or use an existing local PostgreSQL installation.
- Ensure its Windows service is running.
- Know the PostgreSQL administrator username and password.
- Build or install F DORA so that `fdora-desktop.exe` is available.
- Run the setup script under the same Windows user account that will run F DORA. Windows Credential Manager credentials are user-scoped.

The script uses only `127.0.0.1`; it does not configure PostgreSQL to listen on the LAN.

## Run from a source checkout

Open PowerShell in the repository root:

```powershell
Set-ExecutionPolicy -Scope Process Bypass
.\scripts\setup-postgresql.ps1
```

If PostgreSQL uses a non-default port or administrator username:

```powershell
.\scripts\setup-postgresql.ps1 -Port 5433 -PostgresAdminUser postgres
```

If the desktop executable is in a custom location:

```powershell
.\scripts\setup-postgresql.ps1 -DesktopExecutable "C:\Program Files\F DORA\fdora-desktop.exe"
```

The script prompts for the PostgreSQL administrator password using a secure prompt. It then:

1. Locates the PostgreSQL Windows service and starts it if stopped.
2. Locates `psql.exe`.
3. Checks that neither the `fdora` database nor the `fdora_app` role already exists. If either exists, setup stops without changing it.
4. Generates a new random password and creates a new dedicated `fdora_app` role and empty `fdora` database.
5. Stores the connection string using the desktop executable's `--store-db-credential` helper, which writes to Windows Credential Manager.
6. Clears the setup script's in-memory password variables when it exits.

The PostgreSQL administrator password is not saved by the script. The generated application password is not written to a configuration file, source code, command-line argument, or log. The API receives the connection string through its child-process environment when F DORA starts.

## What happens on the next launch

The Tauri application reads the connection string from Windows Credential Manager, starts the bundled `fdora-api.exe` with the connection string in its process environment, and waits for `GET /health/ready`. The API applies pending SQLx migrations on startup.

For development only, setting `DATABASE_URL` in the environment overrides the Credential Manager entry. Do not set this environment variable globally on a production restaurant PC.

## Important limitations

- **This script does not install PostgreSQL.** It configures an existing PostgreSQL Windows service. A guided PostgreSQL installation/bootstrap flow and license review are still required before the promised single-installer experience is complete.
- If multiple PostgreSQL Windows services are installed, setup stops rather than guessing which database server to use. Temporarily stop/remove the unused instance or use a dedicated PostgreSQL installation before retrying.
- The script assumes the PostgreSQL service is configured to accept local TCP password authentication for the supplied administrator account. It does not weaken PostgreSQL authentication settings.
- **If a database named `fdora` already exists, setup stops without modifying it.** Back it up and have an administrator review it; this script intentionally does not take ownership of an existing database, change its schema permissions, or overwrite its data.
- The setup script has not yet been executed against a real Windows/PostgreSQL installation. Test on a disposable PostgreSQL instance first.
- The current installer includes the setup script as a resource, but does not yet launch an elevated first-run wizard automatically.
- Windows Credential Manager protects the connection string for the current Windows user. Do not run setup under a different administrator account from the one that will use the desktop application.
- Database backups, restore verification, PostgreSQL upgrade strategy and installer rollback are still required before production use.
