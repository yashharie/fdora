$ErrorActionPreference = "Stop"

# Dev setup for SQLite — no PostgreSQL needed.
# Sets FDORA_DB_PATH and launches the desktop app.

$dbPath = "$env:APPDATA\F DORA\fdora.db"
$desktopExe = "D:\work\fdora\src-tauri\target\release\fdora-desktop.exe"

New-Item -ItemType Directory -Path (Split-Path $dbPath) -Force | Out-Null
Write-Host "SQLite database will be created at: $dbPath" -ForegroundColor Cyan

$env:FDORA_DB_PATH = $dbPath
$env:FDORA_API_EXECUTABLE = "D:\work\fdora\services\api\target\release\fdora-api.exe"

Write-Host "Starting F DORA..." -ForegroundColor Green
& $desktopExe
