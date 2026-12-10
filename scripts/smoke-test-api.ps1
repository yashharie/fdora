[CmdletBinding()]
param(
    [string]$BaseUrl = "http://127.0.0.1:8787",
    [string]$Token = ""
)

$ErrorActionPreference = "Stop"

function Invoke-ApiGet {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [string]$AuthToken = ""
    )

    $uri = "$($BaseUrl.TrimEnd('/'))$Path"
    Write-Host "GET $uri" -ForegroundColor Cyan
    $headers = @{}
    if ($AuthToken) { $headers["Authorization"] = "Bearer $AuthToken" }
    return Invoke-RestMethod -Method Get -Uri $uri -Headers $headers -TimeoutSec 10
}

function Assert-Properties {
    param(
        [Parameter(Mandatory = $true)]$Object,
        [Parameter(Mandatory = $true)][string[]]$Properties,
        [Parameter(Mandatory = $true)][string]$Context
    )

    foreach ($property in $Properties) {
        if ($null -eq $Object.PSObject.Properties[$property]) {
            throw "$Context response is missing '$property'."
        }
    }
}

try {
    $live = Invoke-ApiGet -Path "/health/live"
    Assert-Properties -Object $live -Properties @("status", "service") -Context "Liveness"
    if ($live.status -ne "ok") {
        throw "Liveness endpoint did not return status 'ok'."
    }
    Write-Host "PASS: API process is live." -ForegroundColor Green

    $ready = Invoke-ApiGet -Path "/health/ready"
    Assert-Properties -Object $ready -Properties @("status", "database") -Context "Readiness"
    if ($ready.status -ne "ready" -or $ready.database -ne "connected") {
        throw "API is not ready or the database is disconnected."
    }
    Write-Host "PASS: PostgreSQL connection is ready." -ForegroundColor Green

    $setupStatus = Invoke-ApiGet -Path "/api/v1/auth/setup-status"
    Assert-Properties -Object $setupStatus -Properties @("initialized") -Context "Setup status"
    Write-Host "PASS: Auth setup status endpoint responded (initialized=$($setupStatus.initialized))." -ForegroundColor Green

    if ($Token) {
        $categories = @(Invoke-ApiGet -Path "/api/v1/categories" -AuthToken $Token)
        foreach ($category in $categories) {
            Assert-Properties -Object $category -Properties @("id", "name", "sort_order") -Context "Category"
        }
        Write-Host "PASS: Categories endpoint returned $($categories.Count) row(s)." -ForegroundColor Green

        $products = @(Invoke-ApiGet -Path "/api/v1/products" -AuthToken $Token)
        foreach ($product in $products) {
            Assert-Properties -Object $product -Properties @("id", "name", "current_price", "is_available") -Context "Product"
        }
        Write-Host "PASS: Products endpoint returned $($products.Count) row(s)." -ForegroundColor Green

        $tables = @(Invoke-ApiGet -Path "/api/v1/tables" -AuthToken $Token)
        foreach ($table in $tables) {
            Assert-Properties -Object $table -Properties @("id", "table_number", "capacity", "is_occupied") -Context "Dining table"
        }
        Write-Host "PASS: Tables endpoint returned $($tables.Count) row(s)." -ForegroundColor Green
    }
    else {
        Write-Host "SKIP: Protected catalog/table endpoints require -Token (verifying unauthenticated rejection instead)." -ForegroundColor Gray
        try {
            [void](Invoke-ApiGet -Path "/api/v1/categories")
            throw "Expected /api/v1/categories without auth to return 401."
        }
        catch {
            if ($_.Exception.Response -and [int]$_.Exception.Response.StatusCode -eq 401) {
                Write-Host "PASS: Protected endpoints reject unauthenticated requests (401)." -ForegroundColor Green
            }
            else {
                throw
            }
        }
    }

    Write-Host "All F DORA API smoke checks passed." -ForegroundColor Green
}
catch {
    Write-Error "F DORA API smoke test failed: $($_.Exception.Message)"
    exit 1
}
