$ErrorActionPreference = "Stop"

$repositoryRoot = Split-Path -Parent $PSScriptRoot
Push-Location $repositoryRoot

try {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw "Rust/Cargo is required. Install the stable Rust toolchain first."
    }
    if (-not (Get-Command npm -ErrorAction SilentlyContinue)) {
        throw "Node.js/npm is required. Install the current Node.js LTS release first."
    }

    # ----------------------------------------------------------------
    # No external database to download — SQLite is embedded in the API
    # ----------------------------------------------------------------

    Write-Host "Generating the F DORA Windows application icon..." -ForegroundColor Cyan
    & (Join-Path $PSScriptRoot "generate-windows-icon.ps1")

    Write-Host "Building the F DORA local API for Windows..." -ForegroundColor Cyan
    cargo build --release --manifest-path "services/api/Cargo.toml"
    if ($LASTEXITCODE -ne 0) {
        throw "The Rust API build failed."
    }

    $apiExecutable = Join-Path $repositoryRoot "services/api/target/release/fdora-api.exe"
    if (-not (Test-Path $apiExecutable)) {
        throw "The API executable was not produced at $apiExecutable"
    }

    Write-Host "Building the F DORA desktop installer..." -ForegroundColor Cyan
    npm install
    if ($LASTEXITCODE -ne 0) {
        throw "npm dependency installation failed."
    }

    npm run tauri -- build
    if ($LASTEXITCODE -ne 0) {
        throw "The Tauri Windows installer build failed."
    }

    Write-Host "Build completed. Check src-tauri/target/release/bundle/nsis for the installer." -ForegroundColor Green
}
finally {
    Pop-Location
}
