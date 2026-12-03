; F DORA installer hooks
; SQLite is embedded in the API executable — no external database needed.
; This hook runs after Tauri has copied all application files.

!macro NSIS_HOOK_POSTINSTALL
    ; Nothing to provision — the SQLite database is created automatically
    ; on first launch by the API executable.
    DetailPrint "F DORA installed successfully. The database will be created on first launch."
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
    ; The database file at %APPDATA%\F DORA\fdora.db is intentionally left
    ; in place so the owner does not lose data on reinstall or upgrade.
!macroend
