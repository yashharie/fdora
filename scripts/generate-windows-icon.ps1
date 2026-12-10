$ErrorActionPreference = "Stop"

$repositoryRoot = Split-Path -Parent $PSScriptRoot
$iconDirectory = Join-Path $repositoryRoot "src-tauri/icons"
$iconPath = Join-Path $iconDirectory "icon.ico"

if (-not (Test-Path $iconDirectory)) {
    New-Item -ItemType Directory -Path $iconDirectory -Force | Out-Null
}

Add-Type -AssemblyName System.Drawing

$appLogoPath = Join-Path $repositoryRoot "src/assets/app-logo.png"
$bitmap = [System.Drawing.Bitmap]::new(256, 256)
$graphics = [System.Drawing.Graphics]::FromImage($bitmap)
$graphics.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
$graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$graphics.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit

$background = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(24, 27, 34))
$gold = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::FromArgb(232, 178, 74))
$white = [System.Drawing.SolidBrush]::new([System.Drawing.Color]::White)
$font = [System.Drawing.Font]::new("Arial", 142, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
$labelFont = [System.Drawing.Font]::new("Arial", 27, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)

try {
    if (Test-Path $appLogoPath) {
        $logoImage = [System.Drawing.Image]::FromFile($appLogoPath)
        try {
            $graphics.DrawImage($logoImage, 0, 0, 256, 256)
        }
        finally {
            $logoImage.Dispose()
        }
    }
    else {
        $graphics.Clear([System.Drawing.Color]::FromArgb(24, 27, 34))
        $graphics.FillEllipse($gold, 18, 18, 220, 220)
        $graphics.FillEllipse($background, 28, 28, 200, 200)
        $graphics.DrawString("F", $font, $gold, 61, 19)
        $graphics.DrawString("DORA", $labelFont, $white, 65, 188)
    }

    $iconHandle = $bitmap.GetHicon()
    $icon = [System.Drawing.Icon]::FromHandle($iconHandle)
    try {
        $stream = [System.IO.File]::Open($iconPath, [System.IO.FileMode]::Create, [System.IO.FileAccess]::Write, [System.IO.FileShare]::None)
        try {
            $icon.Save($stream)
        }
        finally {
            $stream.Dispose()
        }
    }
    finally {
        $icon.Dispose()
        Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class FdoraIconNativeMethods {
    [DllImport("user32.dll", SetLastError = true)]
    public static extern bool DestroyIcon(IntPtr handle);
}
"@ -ErrorAction SilentlyContinue
        [void][FdoraIconNativeMethods]::DestroyIcon($iconHandle)
    }
}
finally {
    $font.Dispose()
    $labelFont.Dispose()
    $background.Dispose()
    $gold.Dispose()
    $white.Dispose()
    $graphics.Dispose()
    $bitmap.Dispose()
}

if (-not (Test-Path $iconPath) -or (Get-Item $iconPath).Length -lt 100) {
    throw "F DORA Windows icon generation failed."
}

Write-Host "Generated Windows application icon: $iconPath" -ForegroundColor Green
