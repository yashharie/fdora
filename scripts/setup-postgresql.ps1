[CmdletBinding()]
param(
    [ValidateRange(1, 65535)]
    [int]$Port = 5432,
    [ValidatePattern('^[a-zA-Z_][a-zA-Z0-9_]{0,62}$')]
    [string]$PostgresAdminUser = "postgres",
    [string]$DesktopExecutable,
    [ValidatePattern("^postgresql.*$")]
    [string]$ServiceName,
    # When -Silent is set the script runs fully non-interactively.
    # It uses the well-known setup password written by the NSIS installer
    # and exits 0 on success, 2 if the database already exists (safe to
    # ignore on reinstall), or 1 on any other error.
    [switch]$Silent,
    # The temporary admin password the NSIS installer set during unattended PG install.
    [string]$SilentAdminPassword = "fdorapgadmin_setup"
)

$ErrorActionPreference = "Stop"

function Get-PlainTextFromSecureString([Security.SecureString]$Value) {
    $pointer = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($Value)
    try {
        return [Runtime.InteropServices.Marshal]::PtrToStringBSTR($pointer)
    }
    finally {
        [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($pointer)
    }
}

function Invoke-PsqlWithInput {
    param(
        [string]$PsqlPath,
        [string]$Database,
        [string]$AdminUser,
        [int]$ServerPort,
        [string]$Sql,
        [string]$AdminPassword
    )

    $start = New-Object System.Diagnostics.ProcessStartInfo
    $start.FileName = $PsqlPath
    $start.Arguments = "-X -v ON_ERROR_STOP=1 -h 127.0.0.1 -p $ServerPort -U $AdminUser -d $Database"
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.EnvironmentVariables["PGPASSWORD"] = $AdminPassword

    $process = New-Object System.Diagnostics.Process
    $process.StartInfo = $start
    [void]$process.Start()
    $process.StandardInput.Write($Sql)
    $process.StandardInput.Close()
    $stdout = $process.StandardOutput.ReadToEnd()
    $stderr = $process.StandardError.ReadToEnd()
    $process.WaitForExit()

    if ($process.ExitCode -ne 0) {
        throw "PostgreSQL setup command failed. $stderr"
    }
    return $stdout
}

$services = @(Get-Service -Name "postgresql*" -ErrorAction SilentlyContinue)
if ($services.Count -eq 0) {
    if ($Silent) {
        Write-Error "No PostgreSQL service found. The installer should have installed it."
        exit 1
    }
    throw "A PostgreSQL Windows service was not found. Install PostgreSQL for Windows first, then run this setup again. The guided PostgreSQL installer will be added to the F DORA installer stage."
}

if ($ServiceName) {
    $service = $services | Where-Object { $_.Name -eq $ServiceName } | Select-Object -First 1
    if (-not $service) { throw "The PostgreSQL service '$ServiceName' was not found." }
}
elseif ($services.Count -gt 1) {
    if ($Silent) {
        # In silent mode prefer postgresql-x64-17, otherwise take the first.
        $service = $services | Where-Object { $_.Name -eq "postgresql-x64-17" } | Select-Object -First 1
        if (-not $service) { $service = $services[0] }
    }
    else {
        $names = ($services | ForEach-Object { $_.Name }) -join ", "
        throw "Multiple PostgreSQL services were found ($names). Specify the intended service with -ServiceName to avoid connecting to the wrong database instance."
    }
}
else {
    $service = $services[0]
}

if ($service.Status -ne "Running") {
    Write-Host "Starting PostgreSQL service '$($service.Name)'..." -ForegroundColor Cyan
    Start-Service -Name $service.Name
    $service = Get-Service -Name $service.Name
    $service.WaitForStatus("Running", [TimeSpan]::FromSeconds(30))
}

$psqlCandidates = @()
if ($env:ProgramFiles) {
    $psqlCandidates += Get-ChildItem -Path (Join-Path $env:ProgramFiles "PostgreSQL") -Filter "psql.exe" -Recurse -ErrorAction SilentlyContinue |
        ForEach-Object { $_.FullName }
}
# When running from the NSIS installer the bundled PostgreSQL is installed
# into a pgsql subfolder of the app install directory (passed via script location).
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
if ($scriptDir) {
    $bundledPsql = Join-Path $scriptDir "pgsql\bin\psql.exe"
    if (Test-Path $bundledPsql) { $psqlCandidates += $bundledPsql }
}
$psqlCommand = Get-Command psql.exe -ErrorAction SilentlyContinue
if ($psqlCommand) { $psqlCandidates += $psqlCommand.Source }
$psqlPath = $psqlCandidates | Select-Object -First 1
if (-not $psqlPath -or -not (Test-Path $psqlPath)) {
    throw "PostgreSQL service is running, but psql.exe could not be found. Repair the PostgreSQL installation or add its bin directory to PATH."
}

Write-Host "F DORA will create/use a dedicated PostgreSQL role and database on this computer." -ForegroundColor Cyan
Write-Host "Only localhost (127.0.0.1) will be used. The PostgreSQL administrator password is not saved." -ForegroundColor Gray

if ($Silent) {
    $adminPassword = $SilentAdminPassword
}
else {
    $secureAdminPassword = Read-Host "Enter the PostgreSQL administrator password" -AsSecureString
    $adminPassword = Get-PlainTextFromSecureString $secureAdminPassword
    if ([string]::IsNullOrWhiteSpace($adminPassword)) {
        throw "The PostgreSQL administrator password cannot be empty."
    }
}

try {
    $randomBytes = New-Object byte[] 48
    $rng = [Security.Cryptography.RandomNumberGenerator]::Create()
    try { $rng.GetBytes($randomBytes) } finally { $rng.Dispose() }
    $appPassword = [Convert]::ToBase64String($randomBytes).TrimEnd('=').Replace('+', '-').Replace('/', '_')
    $sqlPassword = $appPassword.Replace("'", "''")

    # Never take ownership of, alter, or overwrite an existing database.
    # This avoids silently changing permissions or exposing unrelated customer data.
    $existingDatabase = Invoke-PsqlWithInput -PsqlPath $psqlPath -Database "postgres" -AdminUser $PostgresAdminUser -ServerPort $Port -Sql "SELECT datname FROM pg_database WHERE datname = 'fdora';" -AdminPassword $adminPassword
    if (-not [string]::IsNullOrWhiteSpace($existingDatabase.Trim())) {
        if ($Silent) {
            Write-Host "Database 'fdora' already exists - keeping it intact (reinstall)."
            exit 2
        }
        throw "A database named 'fdora' already exists on this PostgreSQL server. F DORA has not modified it. Back it up and review its contents/ownership before proceeding; use a dedicated clean PostgreSQL instance or have an administrator provision a fresh F DORA database."
    }

    $existingRole = Invoke-PsqlWithInput -PsqlPath $psqlPath -Database "postgres" -AdminUser $PostgresAdminUser -ServerPort $Port -Sql "SELECT rolname FROM pg_roles WHERE rolname = 'fdora_app';" -AdminPassword $adminPassword
    if (-not [string]::IsNullOrWhiteSpace($existingRole.Trim())) {
        if ($Silent) {
            Write-Host "Role 'fdora_app' already exists - skipping creation (reinstall)."
            exit 2
        }
        throw "A PostgreSQL role named 'fdora_app' already exists. F DORA has not changed its password or permissions. Ask an administrator to review that role before retrying."
    }

    $bootstrapSql = @"
CREATE ROLE fdora_app LOGIN PASSWORD '$sqlPassword';
CREATE DATABASE fdora OWNER fdora_app;
GRANT ALL PRIVILEGES ON DATABASE fdora TO fdora_app;
"@

    Write-Host "Creating the dedicated F DORA database role and a new empty database..." -ForegroundColor Cyan
    [void](Invoke-PsqlWithInput -PsqlPath $psqlPath -Database "postgres" -AdminUser $PostgresAdminUser -ServerPort $Port -Sql $bootstrapSql -AdminPassword $adminPassword)

    if (-not $DesktopExecutable) {
        $root = Split-Path -Parent $PSScriptRoot
        $candidates = @(
            (Join-Path $root "src-tauri/target/release/fdora-desktop.exe"),
            (Join-Path $env:ProgramFiles "F DORA/fdora-desktop.exe"),
            (Join-Path $env:LOCALAPPDATA "Programs/F DORA/fdora-desktop.exe")
        )
        $DesktopExecutable = $candidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    }
    if (-not $DesktopExecutable -or -not (Test-Path $DesktopExecutable)) {
        throw "The F DORA desktop executable was not found. Build/install F DORA first, then rerun this script with -DesktopExecutable pointing to fdora-desktop.exe."
    }

    $encodedPassword = [Uri]::EscapeDataString($appPassword)
    $connectionString = "postgres://fdora_app:$encodedPassword@127.0.0.1:$Port/fdora"

    Write-Host "Saving the application database credential in Windows Credential Manager..." -ForegroundColor Cyan
    $credentialProcess = New-Object System.Diagnostics.Process
    $credentialStart = New-Object System.Diagnostics.ProcessStartInfo
    $credentialStart.FileName = $DesktopExecutable
    $credentialStart.Arguments = "--store-db-credential"
    $credentialStart.UseShellExecute = $false
    $credentialStart.CreateNoWindow = $true
    $credentialStart.RedirectStandardInput = $true
    $credentialStart.RedirectStandardOutput = $true
    $credentialStart.RedirectStandardError = $true
    $credentialProcess.StartInfo = $credentialStart
    [void]$credentialProcess.Start()
    $credentialProcess.StandardInput.WriteLine($connectionString)
    $credentialProcess.StandardInput.Close()
    $credentialOutput = $credentialProcess.StandardOutput.ReadToEnd()
    $credentialError = $credentialProcess.StandardError.ReadToEnd()
    $credentialProcess.WaitForExit()

    if ($credentialProcess.ExitCode -ne 0) {
        throw "Could not save the database credential. $credentialError"
    }

    Write-Host "Database setup completed successfully." -ForegroundColor Green
    Write-Host "Database: fdora | Role: fdora_app | Host: 127.0.0.1 | Port: $Port"
    Write-Host "The application password is stored in Windows Credential Manager and was not written to a file."
    Write-Host "You can now open F DORA. The API will run database migrations on startup."
}
finally {
    $adminPassword = $null
    $appPassword = $null
    $connectionString = $null
    $sqlPassword = $null
    if ($randomBytes) { [Array]::Clear($randomBytes, 0, $randomBytes.Length) }
    $secureAdminPassword = $null
}
