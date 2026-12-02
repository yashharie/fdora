$ErrorActionPreference = "Stop"

$repositoryRoot = Split-Path -Parent $PSScriptRoot
$iconDirectory = Join-Path $repositoryRoot "src-tauri/icons"
$iconPath = Join-Path $iconDirectory "icon.ico"

if (-not (Test-Path $iconDirectory)) {
    New-Item -ItemType Directory -Path $iconDirectory -Force | Out-Null
}

Add-Type -AssemblyName System.Drawing

$bitmap = New-Object System.Drawing.Bitmap(256, 256)
$graphics = [System.Drawing.Graphics]::FromImage($bitmap)
$graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$graphics.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit

try {
    $background = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(24, 27, 34))
    $gold = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(232, 178, 74))
    $white = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::White)
    $font = New-Object System.Drawing.Font("Arial", 142, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
    $labelFont = New-Object System.Drawing.Font("Arial", 27, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)

    $graphics.Clear([System.Drawing.Color]::FromArgb(24, 27, 34))
    $graphics.FillEllipse($gold, 18, 18, 220, 220)
    $graphics.FillEllipse($background, 28, 28, 200, 200)
    $graphics.DrawString("F", $font, $gold, 61, 19)
    $graphics.DrawString("DORA", $labelFont, $white, 65, 188)

    $icon = [System.Drawing.Icon]::FromHandle($bitmap.GetHicon())
    $stream = [System.IO.File]::Open($iconPath, [System.IO.FileMode]::Create, [System.IO.FileAccess]::Write, [System.IO.FileShare]::None)
    try {
        $icon.Save($stream)
    }
    finally {
        $stream.Dispose()
        $icon.Dispose()
    }

    $font.Dispose()
    $labelFont.Dispose()
    $background.Dispose()
    $gold.Dispose()
    $white.Dispose()
}
finally {
    $graphics.Dispose()
    $bitmap.Dispose()
}

if (-not (Test-Path $iconPath) -or (Get-Item $iconPath).Length -lt 100) {
    throw "F DORA Windows icon generation failed."
}

Write-Host "Generated Windows application icon: $iconPath" -ForegroundColor Green
