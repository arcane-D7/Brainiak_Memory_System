[CmdletBinding()]
param(
    [ValidateSet("full", "core", "memory", "mcp", "gateway")]
    [string[]]$Profiles = @("full", "core", "memory", "mcp", "gateway")
)

$ErrorActionPreference = "Stop"
$manifestPath = "apps/cli/Cargo.toml"
$manifest = Get-Content -Raw -LiteralPath $manifestPath
$requiredFeatures = @("default", "full", "core", "memory", "mcp", "gateway")
$failures = @()

foreach ($feature in $requiredFeatures) {
    if ($manifest -notmatch "(?m)^$feature\s*=") {
        $failures += "missing CLI feature '$feature' in $manifestPath"
    }
}
if ($manifest -match "no-harness") {
    $failures += "negative no-harness feature is forbidden; use positive compositions"
}
if ($manifest -notmatch '(?m)^default\s*=\s*\["full"\]') {
    $failures += "full must remain the default CLI composition"
}

$forbidden = @{
    core = @("brainiak-api", "brainiak-mcp", "brainiak-plugins", "brainiak-harness", "brainiak-indexer")
    memory = @("brainiak-api", "brainiak-harness")
    mcp = @("brainiak-api", "brainiak-harness")
    gateway = @("brainiak-api", "brainiak-mcp", "brainiak-memory", "brainiak-harness")
    full = @()
}
foreach ($profile in $Profiles) {
    $featurePattern = if ($profile -eq "full") { '(?m)^full\s*=' } else { "(?m)^$profile\s*=" }
    if ($manifest -notmatch $featurePattern) {
        $failures += "$profile profile declaration is missing"
    }
    foreach ($package in $forbidden[$profile]) {
        $featureLine = ($manifest -split "`n" | Where-Object { $_ -match "^$profile\s*=" }) -join " "
        if ($featureLine -match [regex]::Escape($package)) {
            $failures += "$profile profile directly enables forbidden package $package"
        }
    }
    Write-Host "$profile profile declaration present"
}

if ($failures.Count -gt 0) {
    Write-Host "PROFILE DEPENDENCY CONTRACT FAILURES:" -ForegroundColor Red
    $failures | ForEach-Object { Write-Host "  - $_" -ForegroundColor Red }
    exit 1
}
Write-Host "Profile dependency contract OK." -ForegroundColor Green
