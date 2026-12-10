[CmdletBinding()]
param([Parameter(Mandatory=$true)][ValidateScript({Test-Path $_ -PathType Leaf})][string]$BackupFile)
$ErrorActionPreference="Stop"

function Find-PgRestore {
  $tool=Get-Command pg_restore.exe -ErrorAction SilentlyContinue
  if($tool){return $tool.Source}
  foreach($bundledDir in @("$env:ProgramFiles\F DORA\pgsql\bin", "$env:LOCALAPPDATA\Programs\F DORA\pgsql\bin")){
    $bundled=Join-Path $bundledDir "pg_restore.exe"
    if(Test-Path $bundled){return $bundled}
  }
  if($env:ProgramFiles){
    $found=Get-ChildItem (Join-Path $env:ProgramFiles "PostgreSQL") -Filter pg_restore.exe -Recurse -ErrorAction SilentlyContinue |
      Sort-Object FullName -Descending | Select-Object -First 1
    if($found){return $found.FullName}
  }
  throw "pg_restore.exe was not found. Install PostgreSQL command-line tools."
}

$resolved=(Resolve-Path $BackupFile).Path
if([IO.Path]::GetExtension($resolved) -ne ".dump"){throw "Expected a PostgreSQL custom-format .dump archive."}
$item=Get-Item $resolved
if($item.Length -le 0){throw "The backup archive is empty."}

# New F DORA backups include a SHA-256 sidecar. Older archives remain
# verifiable by PostgreSQL but cannot be checked against a saved digest.
$checksumPath="$resolved.sha256"
if(Test-Path $checksumPath -PathType Leaf){
  $manifest=(Get-Content -LiteralPath $checksumPath -Raw).Trim()
  if($manifest -notmatch '^([A-Fa-f0-9]{64})\s+(.+)$'){
    throw "The checksum sidecar is malformed. Do not use this backup."
  }
  $expected=$Matches[1].ToLowerInvariant()
  $manifestFile=$Matches[2].Trim()
  if($manifestFile -ne [IO.Path]::GetFileName($resolved)){
    throw "The checksum sidecar refers to a different archive file."
  }
  $actual=(Get-FileHash -LiteralPath $resolved -Algorithm SHA256).Hash.ToLowerInvariant()
  if($actual -ne $expected){throw "SHA-256 mismatch. The backup may be damaged or modified; do not restore it."}
  Write-Host "SHA-256 checksum: verified." -ForegroundColor Green
}else{
  Write-Warning "No SHA-256 sidecar was found. This may be an older backup; integrity cannot be checked against a saved checksum."
}

$toolPath=Find-PgRestore
Write-Host "Checking PostgreSQL archive index: $resolved" -ForegroundColor Cyan
$output=& $toolPath --list $resolved 2>&1
if($LASTEXITCODE -ne 0){throw "The archive could not be read. Do not use it for recovery. $output"}
if(-not ($output | Select-String -Pattern "TABLE DATA|TABLE|SCHEMA" -Quiet)){
  throw "The archive index does not contain expected database objects."
}

Write-Host "Backup archive index is readable." -ForegroundColor Green
Write-Host ("File size: {0:N2} MB" -f ($item.Length/1MB))
Write-Host "This check does not prove every row can be restored. Schedule periodic full restore drills."
