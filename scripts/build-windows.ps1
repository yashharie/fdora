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
    # Download the PostgreSQL 17 silent installer (bundled into the
    # F DORA installer so the client machine needs nothing pre-installed)
    # ----------------------------------------------------------------
    $vendorDir = Join-Path $repositoryRoot "vendor"
    $pgSetup = Join-Path $vendorDir "postgresql-17-setup.exe"
    if (-not (Test-Path $pgSetup)) {
        Write-Host "Downloading PostgreSQL 17 Windows installer..." -ForegroundColor Cyan
        New-Item -ItemType Directory -Path $vendorDir -Force | Out-Null
        $pgUrl = "https://get.enterprisedb.com/postgresql/postgresql-17.5-2-windows-x64.exe"
        $progressPreference = "SilentlyContinue"
        try {
            Invoke-WebRequest -Uri $pgUrl -OutFile $pgSetup -UseBasicParsing
        }
        catch {
            throw "Could not download the PostgreSQL 17 installer from $pgUrl. Check your internet connection and try again, or place the installer manually at vendor/postgresql-17-setup.exe."
        }
        $progressPreference = "Continue"
        if (-not (Test-Path $pgSetup) -or (Get-Item $pgSetup).Length -lt 10MB) {
            throw "The downloaded PostgreSQL installer looks incomplete. Delete vendor/postgresql-17-setup.exe and retry."
        }
        Write-Host "Downloaded PostgreSQL installer: $pgSetup" -ForegroundColor Green
    }
    else {
        Write-Host "Using cached PostgreSQL installer: $pgSetup" -ForegroundColor Gray
    }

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
