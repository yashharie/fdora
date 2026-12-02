[CmdletBinding()]
param(
 [Parameter(Mandatory=$true)][ValidateScript({Test-Path $_ -PathType Leaf})][string]$BackupFile,
 [ValidateRange(1,65535)][int]$Port=5432,
 [ValidatePattern("^[a-zA-Z_][a-zA-Z0-9_]{0,62}$")][string]$AdminUser="postgres",
 [switch]$ConfirmRestore
)
$ErrorActionPreference="Stop"
if(-not $ConfirmRestore){throw "Restore is destructive. Rerun with -ConfirmRestore only when you intend to replace the F DORA database."}
$resolved=(Resolve-Path $BackupFile).Path
if([IO.Path]::GetExtension($resolved) -ne ".dump"){throw "Only PostgreSQL custom-format .dump files are accepted."}
$checksumPath="$resolved.sha256"
if(Test-Path $checksumPath -PathType Leaf){
 $manifest=(Get-Content -LiteralPath $checksumPath -Raw).Trim()
 if($manifest -notmatch '^([A-Fa-f0-9]{64})\\s+(.+)
function Find-PgTool([string]$Name){
 $cmd=Get-Command "$Name.exe" -ErrorAction SilentlyContinue
 if($cmd){return $cmd.Source}
 if($env:ProgramFiles){$found=Get-ChildItem (Join-Path $env:ProgramFiles "PostgreSQL") -Filter "$Name.exe" -Recurse -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1;if($found){return $found.FullName}}
 throw "$Name.exe was not found. Install PostgreSQL command-line tools."
}
function Get-PlainText([Security.SecureString]$Value){
 $ptr=[Runtime.InteropServices.Marshal]::SecureStringToBSTR($Value)
 try{return [Runtime.InteropServices.Marshal]::PtrToStringBSTR($ptr)}finally{[Runtime.InteropServices.Marshal]::ZeroFreeBSTR($ptr)}
}
function Invoke-Psql([string]$Psql,[string]$Sql,[string]$Password){
 $start=New-Object System.Diagnostics.ProcessStartInfo
 $start.FileName=$Psql
 $start.Arguments="-X -v ON_ERROR_STOP=1 -h 127.0.0.1 -p $Port -U $AdminUser -d postgres"
 $start.UseShellExecute=$false;$start.CreateNoWindow=$true
 $start.RedirectStandardInput=$true;$start.RedirectStandardOutput=$true;$start.RedirectStandardError=$true
 $start.EnvironmentVariables["PGPASSWORD"]=$Password
 $process=New-Object System.Diagnostics.Process;$process.StartInfo=$start
 [void]$process.Start();$process.StandardInput.Write($Sql);$process.StandardInput.Close()
 $stdout=$process.StandardOutput.ReadToEnd();$stderr=$process.StandardError.ReadToEnd();$process.WaitForExit()
 if($process.ExitCode -ne 0){throw "PostgreSQL administrative command failed: $stderr"}
 return $stdout
}
$pgRestore=Find-PgTool "pg_restore";$pgDump=Find-PgTool "pg_dump";$psql=Find-PgTool "psql"
$secure=Read-Host "Enter the PostgreSQL administrator password" -AsSecureString
$password=Get-PlainText $secure
if([string]::IsNullOrWhiteSpace($password)){throw "Administrator password cannot be empty."}
$backupDir=Join-Path ([Environment]::GetFolderPath("MyDocuments")) "F DORA Backups"
New-Item -ItemType Directory -Path $backupDir -Force | Out-Null
$stamp=Get-Date -Format "yyyyMMdd-HHmmss"
$safety=Join-Path $backupDir "fdora-before-restore-$stamp.dump"
try{
 Write-Host "Verifying selected archive..." -ForegroundColor Cyan
 & $pgRestore --list $resolved | Out-Null
 if($LASTEXITCODE -ne 0){throw "Selected archive is unreadable. Restore cancelled."}
 Write-Host "Creating a safety backup of the current fdora database..." -ForegroundColor Cyan
 $start=New-Object System.Diagnostics.ProcessStartInfo
 $start.FileName=$pgDump
 $start.Arguments="--format=custom --no-owner --no-acl --host 127.0.0.1 --port $Port --username $AdminUser --dbname fdora --file " + [char]34 + $safety + [char]34
 $start.UseShellExecute=$false;$start.CreateNoWindow=$true
 $start.RedirectStandardOutput=$true;$start.RedirectStandardError=$true
 $start.EnvironmentVariables["PGPASSWORD"]=$password
 $process=New-Object System.Diagnostics.Process;$process.StartInfo=$start
 [void]$process.Start();$stdout=$process.StandardOutput.ReadToEnd();$stderr=$process.StandardError.ReadToEnd();$process.WaitForExit()
 if($process.ExitCode -ne 0 -or -not (Test-Path $safety)){throw "Safety backup failed. Restore cancelled. $stderr"}
 Write-Host "Terminating connections to local fdora database..." -ForegroundColor Cyan
 [void](Invoke-Psql -Psql $psql -Sql "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname='fdora' AND pid <> pg_backend_pid();" -Password $password)
 Write-Host "Restoring archive into fdora..." -ForegroundColor Yellow
 $start=New-Object System.Diagnostics.ProcessStartInfo
 $start.FileName=$pgRestore
 $start.Arguments="--clean --if-exists --no-owner --no-acl --exit-on-error --role fdora_app --host 127.0.0.1 --port $Port --username $AdminUser --dbname fdora " + [char]34 + $resolved + [char]34
 $start.UseShellExecute=$false;$start.CreateNoWindow=$true
 $start.RedirectStandardOutput=$true;$start.RedirectStandardError=$true
 $start.EnvironmentVariables["PGPASSWORD"]=$password
 $process=New-Object System.Diagnostics.Process;$process.StartInfo=$start
 [void]$process.Start();$stdout=$process.StandardOutput.ReadToEnd();$stderr=$process.StandardError.ReadToEnd();$process.WaitForExit()
 if($process.ExitCode -ne 0){throw "Restore failed. Safety backup: $safety. Review database before reopening F DORA. $stderr"}
 Write-Host "Restore completed. Safety backup: $safety" -ForegroundColor Green
 Write-Host "Restart F DORA and verify login, menu, bills, expenses and cash sessions before service."
}finally{$password=$null;$secure=$null}
){throw "Backup checksum sidecar is malformed. Restore cancelled."}
 $expected=$Matches[1].ToLowerInvariant()
 $manifestFile=$Matches[2].Trim()
 if($manifestFile -ne [IO.Path]::GetFileName($resolved)){throw "Backup checksum sidecar names a different archive. Restore cancelled."}
 $actual=(Get-FileHash -LiteralPath $resolved -Algorithm SHA256).Hash.ToLowerInvariant()
 if($actual -ne $expected){throw "Backup SHA-256 mismatch. The archive may be damaged or modified; restore cancelled."}
 Write-Host "Backup SHA-256 checksum verified." -ForegroundColor Green
}else{
 Write-Warning "No SHA-256 sidecar found. This may be a legacy backup; continuing with PostgreSQL archive validation only."
}
function Find-PgTool([string]$Name){
 $cmd=Get-Command "$Name.exe" -ErrorAction SilentlyContinue
 if($cmd){return $cmd.Source}
 if($env:ProgramFiles){$found=Get-ChildItem (Join-Path $env:ProgramFiles "PostgreSQL") -Filter "$Name.exe" -Recurse -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1;if($found){return $found.FullName}}
 throw "$Name.exe was not found. Install PostgreSQL command-line tools."
}
function Get-PlainText([Security.SecureString]$Value){
 $ptr=[Runtime.InteropServices.Marshal]::SecureStringToBSTR($Value)
 try{return [Runtime.InteropServices.Marshal]::PtrToStringBSTR($ptr)}finally{[Runtime.InteropServices.Marshal]::ZeroFreeBSTR($ptr)}
}
function Invoke-Psql([string]$Psql,[string]$Sql,[string]$Password){
 $start=New-Object System.Diagnostics.ProcessStartInfo
 $start.FileName=$Psql
 $start.Arguments="-X -v ON_ERROR_STOP=1 -h 127.0.0.1 -p $Port -U $AdminUser -d postgres"
 $start.UseShellExecute=$false;$start.CreateNoWindow=$true
 $start.RedirectStandardInput=$true;$start.RedirectStandardOutput=$true;$start.RedirectStandardError=$true
 $start.EnvironmentVariables["PGPASSWORD"]=$Password
 $process=New-Object System.Diagnostics.Process;$process.StartInfo=$start
 [void]$process.Start();$process.StandardInput.Write($Sql);$process.StandardInput.Close()
 $stdout=$process.StandardOutput.ReadToEnd();$stderr=$process.StandardError.ReadToEnd();$process.WaitForExit()
 if($process.ExitCode -ne 0){throw "PostgreSQL administrative command failed: $stderr"}
 return $stdout
}
$pgRestore=Find-PgTool "pg_restore";$pgDump=Find-PgTool "pg_dump";$psql=Find-PgTool "psql"
$secure=Read-Host "Enter the PostgreSQL administrator password" -AsSecureString
$password=Get-PlainText $secure
if([string]::IsNullOrWhiteSpace($password)){throw "Administrator password cannot be empty."}
$backupDir=Join-Path ([Environment]::GetFolderPath("MyDocuments")) "F DORA Backups"
New-Item -ItemType Directory -Path $backupDir -Force | Out-Null
$stamp=Get-Date -Format "yyyyMMdd-HHmmss"
$safety=Join-Path $backupDir "fdora-before-restore-$stamp.dump"
try{
 Write-Host "Verifying selected archive..." -ForegroundColor Cyan
 & $pgRestore --list $resolved | Out-Null
 if($LASTEXITCODE -ne 0){throw "Selected archive is unreadable. Restore cancelled."}
 Write-Host "Creating a safety backup of the current fdora database..." -ForegroundColor Cyan
 $start=New-Object System.Diagnostics.ProcessStartInfo
 $start.FileName=$pgDump
 $start.Arguments="--format=custom --no-owner --no-acl --host 127.0.0.1 --port $Port --username $AdminUser --dbname fdora --file " + [char]34 + $safety + [char]34
 $start.UseShellExecute=$false;$start.CreateNoWindow=$true
 $start.RedirectStandardOutput=$true;$start.RedirectStandardError=$true
 $start.EnvironmentVariables["PGPASSWORD"]=$password
 $process=New-Object System.Diagnostics.Process;$process.StartInfo=$start
 [void]$process.Start();$stdout=$process.StandardOutput.ReadToEnd();$stderr=$process.StandardError.ReadToEnd();$process.WaitForExit()
 if($process.ExitCode -ne 0 -or -not (Test-Path $safety)){throw "Safety backup failed. Restore cancelled. $stderr"}
 Write-Host "Terminating connections to local fdora database..." -ForegroundColor Cyan
 [void](Invoke-Psql -Psql $psql -Sql "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname='fdora' AND pid <> pg_backend_pid();" -Password $password)
 Write-Host "Restoring archive into fdora..." -ForegroundColor Yellow
 $start=New-Object System.Diagnostics.ProcessStartInfo
 $start.FileName=$pgRestore
 $start.Arguments="--clean --if-exists --no-owner --no-acl --exit-on-error --role fdora_app --host 127.0.0.1 --port $Port --username $AdminUser --dbname fdora " + [char]34 + $resolved + [char]34
 $start.UseShellExecute=$false;$start.CreateNoWindow=$true
 $start.RedirectStandardOutput=$true;$start.RedirectStandardError=$true
 $start.EnvironmentVariables["PGPASSWORD"]=$password
 $process=New-Object System.Diagnostics.Process;$process.StartInfo=$start
 [void]$process.Start();$stdout=$process.StandardOutput.ReadToEnd();$stderr=$process.StandardError.ReadToEnd();$process.WaitForExit()
 if($process.ExitCode -ne 0){throw "Restore failed. Safety backup: $safety. Review database before reopening F DORA. $stderr"}
 Write-Host "Restore completed. Safety backup: $safety" -ForegroundColor Green
 Write-Host "Restart F DORA and verify login, menu, bills, expenses and cash sessions before service."
}finally{$password=$null;$secure=$null}
