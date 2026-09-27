# Compare direct Cargo dependency manifests with the S97 product baseline.
# This intentionally ignores transitive cargo-tree output.

[CmdletBinding()]
param(
    [string]$BaselinePath = "docs/architecture/product-dependency-baseline.s97.json"
)

$ErrorActionPreference = "Stop"

function Get-ManifestDependencies {
    param(
        [Parameter(Mandatory)] [string]$Path,
        [Parameter(Mandatory)] [string]$Section
    )

    $activeSection = ""
    $workspace = @()
    $external = @()
    $dev = @()

    foreach ($line in Get-Content -LiteralPath $Path) {
        if ($line -match '^\s*\[([^\]]+)\]') {
            $activeSection = $Matches[1]
            continue
        }
        if ($line -match '^\s*(?:#|$)') { continue }
        if ($line -notmatch '^\s*([A-Za-z0-9_-]+)(?:\.workspace)?\s*=') { continue }

        $name = $Matches[1]
        if ($activeSection -eq "dev-dependencies") {
            $dev += $name
            continue
        }
        if ($activeSection -ne "dependencies") { continue }

        if ($name -like "brainiak-*" -or $line -match 'path\s*=') {
            $workspace += $name
        } else {
            $external += $name
        }
    }

    [pscustomobject]@{
        workspace = @($workspace | Sort-Object -Unique)
        external = @($external | Sort-Object -Unique)
        dev = @($dev | Sort-Object -Unique)
    }
}

if (-not (Test-Path -LiteralPath $BaselinePath)) {
    throw "Baseline not found: $BaselinePath"
}

$baseline = Get-Content -Raw -LiteralPath $BaselinePath | ConvertFrom-Json
$failures = @()

foreach ($property in $baseline.products.psobject.Properties) {
    $product = $property.Value
    $manifest = $product.manifest
    if (-not (Test-Path -LiteralPath $manifest)) {
        $failures += "$($property.Name): manifest missing: $manifest"
        continue
    }

    $observed = Get-ManifestDependencies -Path $manifest -Section "dependencies"
    $expectedWorkspace = @($product.direct_workspace | Sort-Object -Unique)
    $expectedExternal = @($product.direct_external | Sort-Object -Unique)
    $expectedDev = @($product.dev_dependencies | Sort-Object -Unique)

    $workspaceAdded = @($observed.workspace | Where-Object { $_ -notin $expectedWorkspace })
    $workspaceRemoved = @($expectedWorkspace | Where-Object { $_ -notin $observed.workspace })
    $externalAdded = @($observed.external | Where-Object { $_ -notin $expectedExternal })
    $externalRemoved = @($expectedExternal | Where-Object { $_ -notin $observed.external })
    $devAdded = @($observed.dev | Where-Object { $_ -notin $expectedDev })
    $devRemoved = @($expectedDev | Where-Object { $_ -notin $observed.dev })

    if ($workspaceAdded.Count -gt 0) { $failures += "$($property.Name): workspace added: $($workspaceAdded -join ', ')" }
    if ($workspaceRemoved.Count -gt 0) { $failures += "$($property.Name): workspace removed: $($workspaceRemoved -join ', ')" }
    if ($externalAdded.Count -gt 0) { $failures += "$($property.Name): external added: $($externalAdded -join ', ')" }
    if ($externalRemoved.Count -gt 0) { $failures += "$($property.Name): external removed: $($externalRemoved -join ', ')" }
    if ($devAdded.Count -gt 0) { $failures += "$($property.Name): dev dependency added: $($devAdded -join ', ')" }
    if ($devRemoved.Count -gt 0) { $failures += "$($property.Name): dev dependency removed: $($devRemoved -join ', ')" }

    Write-Host "$($property.Name): workspace=$($observed.workspace.Count), external=$($observed.external.Count), dev=$($observed.dev.Count)"
}

if ($failures.Count -gt 0) {
    Write-Host "PRODUCT DEPENDENCY BASELINE DRIFT:" -ForegroundColor Red
    $failures | ForEach-Object { Write-Host "  - $_" -ForegroundColor Red }
    exit 1
}

Write-Host "Product dependency baseline OK ($($baseline.baseline))." -ForegroundColor Green
