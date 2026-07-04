#!/usr/bin/env pwsh
<#
.SYNOPSIS
  Brainiak release version bump — updates build-meta.json and Cargo.toml workspace version.

.DESCRIPTION
  Bumps one component of the SemVer release tag and resets the dev build counter.
  Does NOT build or install — run 'pnpm update' after to deploy the new version.

.PARAMETER BumpType
  Which component to bump: major | minor | patch

.EXAMPLE
  .\scripts\release.ps1 -BumpType minor   # 0.1.0 → 0.2.0
  .\scripts\release.ps1 -BumpType patch   # 0.1.0 → 0.1.1
  .\scripts\release.ps1 -BumpType major   # 0.1.0 → 1.0.0
#>

param(
    [Parameter(Mandatory)]
    [ValidateSet("major", "minor", "patch")]
    [string] $BumpType
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot

function Write-Step { param($t) Write-Host "`n>>> $t" -ForegroundColor Cyan }
function Write-OK   { param($t) Write-Host "  ✓ $t" -ForegroundColor Green }
function Write-Warn { param($t) Write-Host "  ⚠ $t" -ForegroundColor Yellow }

# ── Pre-flight: Version consistency check ────────────────────────────────────
function Assert-Version-Consistency {
    Write-Host "Checking version consistency..."

    # Workspace Cargo.toml
    $workspaceVersion = (Select-String -Path "Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value

    # Tauri config
    $tauriConfig = Get-Content "apps/desktop/src-tauri/tauri.conf.json" -Raw | ConvertFrom-Json
    $tauriVersion = $tauriConfig.version

    # Desktop Cargo.toml
    $desktopVersion = (Select-String -Path "apps/desktop/src-tauri/Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value

    # Build meta
    $buildMeta = Get-Content "build-meta.json" -Raw | ConvertFrom-Json
    $buildMetaVersion = $buildMeta.release

    Write-Host "  Workspace:    $workspaceVersion"
    Write-Host "  Tauri:        $tauriVersion"
    Write-Host "  Desktop:      $desktopVersion"
    Write-Host "  Build Meta:   $buildMetaVersion"

    if ($workspaceVersion -ne $tauriVersion -or $workspaceVersion -ne $desktopVersion -or $workspaceVersion -ne $buildMetaVersion) {
        Write-Error "Version mismatch detected! All versions must be aligned."
        Write-Error "  Workspace=$workspaceVersion Tauri=$tauriVersion Desktop=$desktopVersion BuildMeta=$buildMetaVersion"
        exit 1
    }

    Write-Host "✅ All versions aligned to $workspaceVersion"
}

Assert-Version-Consistency

# ── 1. Read current version from build-meta.json ─────────────────────────────
Write-Step "Reading current version…"

$metaPath  = Join-Path $Root "build-meta.json"
$meta      = Get-Content $metaPath -Raw | ConvertFrom-Json
$current   = $meta.release

if ($current -notmatch '^\d+\.\d+\.\d+$') {
    Write-Error "build-meta.json release '$current' is not valid SemVer (X.Y.Z)."
    exit 1
}

$parts = $current.Split('.')
[int] $major = $parts[0]
[int] $minor = $parts[1]
[int] $patch = $parts[2]

# ── 2. Bump ───────────────────────────────────────────────────────────────────
switch ($BumpType) {
    "major" { $major++; $minor = 0; $patch = 0 }
    "minor" { $minor++; $patch = 0 }
    "patch" { $patch++ }
}

$newVersion = "$major.$minor.$patch"
Write-OK "$current  →  $newVersion  ($BumpType bump)"

# ── 3. Confirm ────────────────────────────────────────────────────────────────
$confirm = Read-Host "`n  Bump release to $newVersion and reset dev build counter? [y/N]"
if ($confirm -notmatch '^[Yy]') {
    Write-Warn "Aborted."
    exit 0
}

# ── 4. Update build-meta.json ─────────────────────────────────────────────────
Write-Step "Updating build-meta.json…"

$meta.release    = $newVersion
$meta.build      = 0
$meta.last_built = (Get-Date -Format "yyyy-MM-dd")
$meta | ConvertTo-Json -Depth 2 | Set-Content $metaPath -Encoding UTF8
Write-OK "build-meta.json → release=$newVersion, build=0"

# ── 5. Update workspace Cargo.toml ────────────────────────────────────────────
Write-Step "Updating Cargo.toml workspace version…"

$cargoPath    = Join-Path $Root "Cargo.toml"
$cargoContent = Get-Content $cargoPath -Raw

# Replace exactly the version line inside [workspace.package] section.
# The pattern matches 'version = "X.Y.Z"' with the OLD version value.
$escapedOld = [regex]::Escape("version = `"$current`"")
if ($cargoContent -match $escapedOld) {
    $cargoContent = $cargoContent -replace $escapedOld, "version = `"$newVersion`""
    Set-Content $cargoPath -Value $cargoContent -Encoding UTF8 -NoNewline
    Write-OK "Cargo.toml → version = `"$newVersion`""
} else {
    Write-Warn "Could not find 'version = `"$current`"' in Cargo.toml — update it manually."
}

# ── 6. Update desktop src-tauri/Cargo.toml ───────────────────────────────────
Write-Step "Updating apps/desktop/src-tauri/Cargo.toml…"

$tauriCargoPath = Join-Path $Root "apps\desktop\src-tauri\Cargo.toml"
if (Test-Path $tauriCargoPath) {
    $tauriContent = Get-Content $tauriCargoPath -Raw
    if ($tauriContent -match $escapedOld) {
        $tauriContent = $tauriContent -replace $escapedOld, "version = `"$newVersion`""
        Set-Content $tauriCargoPath -Value $tauriContent -Encoding UTF8 -NoNewline
        Write-OK "src-tauri/Cargo.toml → version = `"$newVersion`""
    } else {
        Write-Warn "src-tauri/Cargo.toml did not contain version `"$current`" — skipping."
    }
} else {
    Write-Warn "src-tauri/Cargo.toml not found — skipping."
}

# ── 7. Summary ────────────────────────────────────────────────────────────────
Write-Host ""
Write-Host "  ┌────────────────────────────────────────────────┐" -ForegroundColor Green
Write-Host "  │  Release bump complete                         │" -ForegroundColor Green
Write-Host "  │                                                │" -ForegroundColor Green
Write-Host "  │  Old: $current$((' ' * (38 - $current.Length)))│" -ForegroundColor Green
Write-Host "  │  New: $newVersion$((' ' * (38 - $newVersion.Length)))│" -ForegroundColor Green
Write-Host "  │                                                │" -ForegroundColor Green
Write-Host "  │  Next steps:                                   │" -ForegroundColor Green
Write-Host "  │    pnpm update:no-launch  (build + install)   │" -ForegroundColor Green
Write-Host "  │    git tag v$newVersion                           │" -ForegroundColor Green
Write-Host "  └────────────────────────────────────────────────┘" -ForegroundColor Green
Write-Host ""
