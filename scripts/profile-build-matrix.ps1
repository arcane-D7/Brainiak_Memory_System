[CmdletBinding()]
param(
    [ValidateSet("full", "core", "memory", "mcp", "gateway")]
    [string[]]$Profiles = @("full", "core", "memory", "mcp", "gateway"),
    [switch]$Release,
    [string]$EvidenceDirectory = "artifacts/profile-builds"
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $EvidenceDirectory | Out-Null
$cargo = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
if (-not (Test-Path $cargo)) { $cargo = "cargo" }

foreach ($profile in $Profiles) {
    $featureArgs = if ($profile -eq "full") { @("--features", "full") } else { @("--no-default-features", "--features", $profile) }
    $buildArgs = @("build", "-p", "brainiak-cli") + $featureArgs
    if ($Release) { $buildArgs += "--release" }
    Write-Host "Building profile: $profile"
    & $cargo @buildArgs
    if ($LASTEXITCODE -ne 0) { throw "Profile build failed: $profile" }

    $configuration = if ($Release) { "release" } else { "debug" }
    $binary = Join-Path (Get-Location) "target/$configuration/brainiak.exe"
    if (-not (Test-Path $binary)) { throw "Profile binary missing: $binary" }
    & (Join-Path $PSScriptRoot "profile-smoke.ps1") -Profile $profile -Binary $binary -OutputPath (Join-Path $EvidenceDirectory "$profile-smoke.json")
    if ($LASTEXITCODE -ne 0) { throw "Profile smoke failed: $profile" }
    & (Join-Path $PSScriptRoot "collect-artifact-evidence.ps1") -Profile $profile -ArtifactPath $binary -Target "windows-x86_64" -OutputDirectory $EvidenceDirectory
    if ($LASTEXITCODE -ne 0) { throw "Profile evidence failed: $profile" }
}

& (Join-Path $PSScriptRoot "check-profile-dependencies.ps1") -Profiles $Profiles
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Host "Profile build matrix passed: $($Profiles -join ', ')" -ForegroundColor Green
