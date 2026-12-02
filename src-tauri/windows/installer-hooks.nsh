; F DORA installer hooks
; Runs after Tauri has copied all application files to $INSTDIR.
; Silently installs PostgreSQL 17 when it is not already present, then
; provisions the fdora database role and stores the connection string in
; Windows Credential Manager.

!macro NSIS_HOOK_POSTINSTALL
    ; ----------------------------------------------------------------
    ; Step 1 — ensure a PostgreSQL service is present
    ; Use sc query to check without needing external plugins.
    ; ----------------------------------------------------------------
    nsExec::ExecToStack 'sc query "postgresql-x64-17"'
    Pop $0  ; exit code
    Pop $1  ; output
    ${If} $0 <> 0
        ; No PostgreSQL 17 service found: run the bundled silent installer.
        DetailPrint "Installing PostgreSQL 17 (this may take a minute)..."
        SetDetailsPrint listonly
        ExecWait '"$INSTDIR\postgresql-17-setup.exe" --mode unattended --unattendedmodeui none --superpassword "fdorapgadmin_setup" --serverport 5432 --datadir "$APPDATA\fdora-pgdata" --prefix "$INSTDIR\pgsql"' $0
        SetDetailsPrint both
        ${If} $0 <> 0
            MessageBox MB_ICONEXCLAMATION "PostgreSQL installation encountered a problem (exit $0). F DORA may not start correctly. You can install PostgreSQL manually from postgresql.org and re-run this installer."
        ${EndIf}
        ; Wait for the service to start
        Sleep 3000
    ${EndIf}

    ; ----------------------------------------------------------------
    ; Step 2 — run the non-interactive F DORA database setup
    ; ----------------------------------------------------------------
    DetailPrint "Setting up the F DORA database..."
    SetDetailsPrint listonly
    nsExec::ExecToLog 'powershell.exe -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File "$INSTDIR\setup-postgresql.ps1" -Silent -DesktopExecutable "$INSTDIR\${MAINBINARYNAME}.exe"'
    Pop $0
    SetDetailsPrint both
    ${If} $0 <> 0
        ; Setup failed — most likely the database already exists (reinstall).
        ; This is not fatal: the existing database is kept intact.
        DetailPrint "Database setup returned $0 — if reinstalling, the existing database was kept."
    ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
    ; Nothing to do on uninstall: we deliberately leave the fdora database
    ; and the PostgreSQL service in place so the owner does not lose data.
!macroend
