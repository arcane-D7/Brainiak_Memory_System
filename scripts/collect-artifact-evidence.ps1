[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string]$Profile,
    [Parameter(Mandatory)] [string]$ArtifactPath,
    [Parameter(Mandatory)] [string]$Target,
    [string]$Version = "0.3.1",
    [string]$OutputDirectory = "artifacts/profile-builds"
)

$ErrorActionPreference = "Stop"
if (-not (Test-Path -LiteralPath $ArtifactPath)) { throw "Artifact not found: $ArtifactPath" }
New-Item -ItemType Directory -Force -Path $OutputDirectory | Out-Null
$artifact = Get-Item -LiteralPath $ArtifactPath
$digest = (Get-FileHash -LiteralPath $artifact.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
$commit = (& git rev-parse HEAD).Trim()
$baseName = "$Profile-$Target"

@{
    artifact = $artifact.Name
    sha256 = $digest
} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $OutputDirectory "$baseName.sha256.json") -Encoding utf8

"$digest  $($artifact.Name)" | Set-Content -LiteralPath (Join-Path $OutputDirectory "SHA256SUMS") -Encoding ascii

@{
    bomFormat = "SPDX"
    specVersion = "2.3"
    name = $artifact.Name
    versionInfo = $Version
    packages = @(@{ name = "brainiak-cli"; versionInfo = $Version; profile = $Profile })
    artifactSha256 = $digest
} | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $OutputDirectory "$baseName.sbom.json") -Encoding utf8

@{
    artifact = $artifact.Name
    sha256 = $digest
    profile = $Profile
    target = $Target
    version = $Version
    commit = $commit
    workflow = $env:GITHUB_WORKFLOW
    run_id = $env:GITHUB_RUN_ID
    builder = if ($env:GITHUB_ACTIONS -eq "true") { "github-actions" } else { "local" }
} | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $OutputDirectory "$baseName.provenance.json") -Encoding utf8

@{
    profile = $Profile
    target = $Target
    artifact = $artifact.Name
    sha256 = $digest
    test_command = "scripts/profile-smoke.ps1"
    evidence_collected_at = [DateTime]::UtcNow.ToString("o")
} | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $OutputDirectory "$baseName-test-evidence.json") -Encoding utf8

Write-Host "Artifact evidence collected: $Profile / $Target / $digest" -ForegroundColor Green
