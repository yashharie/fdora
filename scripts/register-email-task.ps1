$ErrorActionPreference = "Stop"

# Registers (or removes) the "F DORA Email Delivery" scheduled task so the
# daily report email is delivered even while the F DORA desktop window is
# closed. The task runs the installed desktop executable with
# --run-email-worker every 15 minutes; the worker reads the database
# connection string and the SMTP password from Windows Credential Manager.
#
# Usage:
#   .\register-email-task.ps1                       # register using the installed location
#   .\register-email-task.ps1 -ExecutablePath "C:\Program Files\F DORA\F DORA.exe"
#   .\register-email-task.ps1 -Remove               # remove the task

param(
    [string]$ExecutablePath = "",
    [switch]$Remove
)

$taskName = "F DORA Email Delivery"

if ($Remove) {
    $existing = Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue
    if ($existing) {
        Unregister-ScheduledTask -TaskName $taskName -Confirm:$false
        Write-Host "Removed the $taskName scheduled task." -ForegroundColor Green
    }
    else {
        Write-Host "No $taskName scheduled task exists." -ForegroundColor Yellow
    }
    exit 0
}

if (-not $ExecutablePath) {
    $candidates = @(
        "C:\Program Files\F DORA\fdora-desktop.exe",
        (Join-Path $env:LOCALAPPDATA "Programs\F DORA\fdora-desktop.exe"),
        "C:\Program Files\F DORA\F DORA.exe",
        (Join-Path $env:LOCALAPPDATA "Programs\F DORA\F DORA.exe")
    )
    foreach ($candidate in $candidates) {
        if (Test-Path $candidate) { $ExecutablePath = $candidate; break }
    }
}

if (-not $ExecutablePath -or -not (Test-Path $ExecutablePath)) {
    throw "Could not find the installed F DORA desktop executable. Pass -ExecutablePath pointing to the installed fdora-desktop.exe."
}

$action = New-ScheduledTaskAction -Execute $ExecutablePath -Argument "--run-email-worker"
$trigger = New-ScheduledTaskTrigger -Once -At (Get-Date).AddMinutes(1) -RepetitionInterval (New-TimeSpan -Minutes 15) -RepetitionDuration (New-TimeSpan -Days 3650)
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -DontStopOnIdleEnd -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
$principal = New-ScheduledTaskPrincipal -UserId $env:USERNAME -LogonType Interactive -RunLevel Limited

Register-ScheduledTask `
    -TaskName $taskName `
    -Action $action `
    -Trigger $trigger `
    -Settings $settings `
    -Principal $principal `
    -Description "Delivers the F DORA daily report email while the desktop window is closed." `
    -Force | Out-Null

Write-Host "Registered the $taskName scheduled task." -ForegroundColor Green
Write-Host "It runs: `"$ExecutablePath`" --run-email-worker"
Write-Host "The task starts only while this Windows user is signed in, because the SMTP password and database credential are stored per user in Windows Credential Manager."
