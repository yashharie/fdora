[CmdletBinding()]
param([Parameter(Mandatory=$true)][ValidateScript({Test-Path $_ -PathType Leaf})][string]$BackupFile)
$ErrorActionPreference="Stop"
$tool=Get-Command pg_restore.exe -ErrorAction SilentlyContinue
$toolPath=if($tool){$tool.Source}else{$null}
if(-not $toolPath -and $env:ProgramFiles){
  $found=Get-ChildItem (Join-Path $env:ProgramFiles "PostgreSQL") -Filter pg_restore.exe -Recurse -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
  if($found){$toolPath=$found.FullName}
}
if(-not $toolPath){throw "pg_restore.exe was not found. Install PostgreSQL command-line tools."}
$resolved=(Resolve-Path $BackupFile).Path
if([IO.Path]::GetExtension($resolved) -ne ".dump"){throw "Expected a PostgreSQL custom-format .dump archive."}
Write-Host "Checking backup archive: $resolved" -ForegroundColor Cyan
$output=& $toolPath --list $resolved 2>&1
if($LASTEXITCODE -ne 0){throw "The archive could not be read. Do not use it for recovery. $output"}
if(-not ($output | Select-String -Pattern "TABLE DATA|TABLE|SCHEMA" -Quiet)){throw "The archive index does not contain expected database objects."}
$item=Get-Item $resolved
Write-Host "Backup archive index is readable." -ForegroundColor Green
Write-Host ("File size: {0:N2} MB" -f ($item.Length/1MB))
Write-Host "This check does not prove every row can be restored. Keep another independent copy."
