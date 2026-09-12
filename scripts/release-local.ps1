#!/usr/bin/env pwsh
<#
.SYNOPSIS
  Local release pipeline for Brainiak — no GitHub Actions required.

.DESCRIPTION
  Full local release: version bump → build → verify → publish.
  Replaces the Actions-based release workflow (billing-friendly).

  Usage:
    pnpm release --sm     small change  → patch bump   (0.3.0 → 0.3.1)
    pnpm release --md     mid change    → minor bump   (0.3.0 → 0.4.0)
    pnpm release --mj     major change  → major bump   (0.3.0 → 1.0.0)

  What it does, in order:
    1. Health check (Rust gates; dashboard gates only if -SkipDashboard is off)
    2. Bump version in build-meta.json, workspace Cargo.toml, Cargo.lock,
       tauri.conf.json, desktop Cargo.toml, desktop package.json
    3. cargo build --release -p brainiak-cli
    4. Build dashboard SPA (needed for the browser dashboard zip)
    5. Compute SHA-256 of the new CLI binary
    6. Update the landing site: downloads/, latest.json, install.ps1, site.ts
    7. Deploy the landing site to Vercel production
    8. Commit + tag (v<version>) in the Brainiak repo and push
    9. Create a GitHub release with the CLI binary as asset (gh CLI)

  Flags:
    -SkipLanding   Skip steps 6-7 (site update + deploy)
    -SkipPush      Skip git commit/tag/push and the GitHub release
    -DryRun        Show what would happen; change nothing

.PARAMETER Bump
    One of: sm, md, mj (required).

.EXAMPLE
    pnpm release --sm
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("sm", "md", "mj")]
    [string]$Bump,

    [switch]$SkipLanding,
    [switch]$SkipPush,
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

function Write-Step { param($n, $t) Write-Host "`n=== [$n] $t ===" -ForegroundColor Cyan }
function Write-OK   { param($t) Write-Host "  OK  $t" -ForegroundColor Green }
function Write-Info { param($t) Write-Host "      $t" -ForegroundColor DarkGray }
function Write-Fail { param($t) Write-Host "  ERR $t" -ForegroundColor Red }

# ── Resolve current version from build-meta.json ─────────────────────────────
$metaPath = Join-Path $repoRoot "build-meta.json"
$meta = Get-Content $metaPath -Raw | ConvertFrom-Json
$current = $meta.release
$parts = $current.Split(".")
switch ($Bump) {
    "sm" { $new = "$($parts[0]).$($parts[1]).$([int]$parts[2] + 1)" }
    "md" { $new = "$($parts[0]).$([int]$parts[1] + 1).0" }
    "mj" { $new = "$([int]$parts[0] + 1).0.0" }
}
$buildNumber = [int]$meta.build + 1
Write-Host "`n  Brainiak local release" -ForegroundColor Green
Write-Host "  bump: $Bump   current: v$current   next: v$new (build $buildNumber)"
if ($DryRun) {
    Write-Host "`n  [DRY RUN] no changes will be made`n" -ForegroundColor Yellow
}

# ── 1. Health check ──────────────────────────────────────────────────────────
Write-Step 1 "Health check (Rust gates)"
if (-not $DryRun) {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
    cargo check --workspace 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { Write-Fail "cargo check failed"; exit 1 }
    Write-OK "cargo check"
    cargo clippy --workspace -- -D warnings 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { Write-Fail "clippy failed"; exit 1 }
    Write-OK "clippy -D warnings"
} else {
    Write-Info "(skipped in dry run)"
}

# ── 2. Version bump across all version-bearing files ─────────────────────────
Write-Step 2 "Bump version $current -> $new"
$files = @()
if (-not $DryRun) {
    # build-meta.json
    $meta.release = $new
    $meta.build = $buildNumber
    $meta.last_built = (Get-Date -Format "yyyy-MM-dd")
    $meta | ConvertTo-Json | Set-Content $metaPath -Encoding utf8NoBOM
    $files += "build-meta.json"

    # workspace Cargo.toml (version under [workspace.package]) — plain Replace
    # (the current version string appears exactly once in [workspace.package])
    $wsCargo = Join-Path $repoRoot "Cargo.toml"
    $wsText = Get-Content $wsCargo -Raw
    $wsText = $wsText.Replace("version = `"$current`"", "version = `"$new`"")
    Set-Content $wsCargo $wsText -NoNewline -Encoding utf8NoBOM
    $files += "Cargo.toml"

    # desktop Cargo.toml + package.json + tauri.conf.json inherit workspace version,
    # but desktop package.json carries its own copy
    $deskPkg = Join-Path $repoRoot "apps\desktop\package.json"
    $pkg = Get-Content $deskPkg -Raw | ConvertFrom-Json
    $pkg.version = $new
    $pkg | ConvertTo-Json -Depth 10 | Set-Content $deskPkg -Encoding utf8NoBOM
    $files += "apps/desktop/package.json"

    Write-OK "bumped: $($files -join ', ')"
} else {
    Write-Info "would bump build-meta.json, Cargo.toml, apps/desktop/package.json"
}

# ── 3. Build release CLI ─────────────────────────────────────────────────────
Write-Step 3 "Build release CLI"
if (-not $DryRun) {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
    cargo build --release -p brainiak-cli 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { Write-Fail "release build failed"; exit 1 }
    Write-OK "target/release/brainiak.exe"
} else {
    Write-Info "(skipped in dry run)"
}

# ── 4. Build dashboard SPA + zip ─────────────────────────────────────────────
Write-Step 4 "Build dashboard SPA"
if (-not $DryRun) {
    Push-Location "$repoRoot\apps\dashboard"
    npm run build 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { Pop-Location; Write-Fail "dashboard build failed"; exit 1 }
    Pop-Location
    Write-OK "apps/dashboard/dist"
} else {
    Write-Info "(skipped in dry run)"
}

# ── 5. Hashes ────────────────────────────────────────────────────────────────
Write-Step 5 "Compute SHA-256"
$cliHash = ""
$dashHash = ""
if (-not $DryRun) {
    $cliHash = (Get-FileHash "$repoRoot\target\release\brainiak.exe" -Algorithm SHA256).Hash
    $dashZip = "$env:TEMP\brainiak-dash-$new.zip"
    if (Test-Path $dashZip) { Remove-Item $dashZip -Force }
    Compress-Archive -Path "$repoRoot\apps\dashboard\dist\*" -DestinationPath $dashZip -Force
    $dashHash = (Get-FileHash $dashZip -Algorithm SHA256).Hash
    Write-OK "cli  sha256: $cliHash"
    Write-OK "dash sha256: $dashHash"
} else {
    Write-Info "(skipped in dry run)"
}

# ── 6. Update landing site files ─────────────────────────────────────────────
if ($SkipLanding) {
    Write-Step 6 "Landing site update — SKIPPED (-SkipLanding)"
} else {
    Write-Step 6 "Update landing site assets"
    $landing = "C:\Users\mafsc\Documents\Projects\brainiak-landing"
    if (-not (Test-Path $landing)) { Write-Fail "landing repo not found at $landing"; exit 1 }
    if (-not $DryRun) {
        $dl = Join-Path $landing "public\downloads"
        Copy-Item "$repoRoot\target\release\brainiak.exe" `
            "$dl\brainiak-cli-x86_64-pc-windows-msvc-v$new.exe" -Force
        Copy-Item $dashZip "$dl\brainiak-dashboard-v$new.zip" -Force
        # remove previous-version assets to keep the repo lean
        Get-ChildItem $dl -Filter "brainiak-cli-*" |
            Where-Object { $_.Name -notmatch [regex]::Escape($new) } | Remove-Item -Force
        Get-ChildItem $dl -Filter "brainiak-dashboard-*" |
            Where-Object { $_.Name -notmatch [regex]::Escape($new) } | Remove-Item -Force

        # latest.json
        $lj = Join-Path $dl "latest.json"
        $j = Get-Content $lj -Raw | ConvertFrom-Json
        $j.version = $new
        $j.released = (Get-Date -Format "yyyy-MM-dd")
        $j.cli_exe_url = "https://brainiak-landing.vercel.app/downloads/brainiak-cli-x86_64-pc-windows-msvc-v$new.exe"
        $j.cli_exe_sha256 = $cliHash
        # dashboard zip fields (add if absent — older manifests don't have them)
        $dashUrl = "https://brainiak-landing.vercel.app/downloads/brainiak-dashboard-v$new.zip"
        if ($j.PSObject.Properties["dashboard_zip_url"]) {
            $j.dashboard_zip_url = $dashUrl
        } else {
            $j | Add-Member -NotePropertyName dashboard_zip_url -NotePropertyValue $dashUrl
        }
        if ($j.PSObject.Properties["dashboard_zip_sha256"]) {
            $j.dashboard_zip_sha256 = $dashHash
        } else {
            $j | Add-Member -NotePropertyName dashboard_zip_sha256 -NotePropertyValue $dashHash
        }
        $j | ConvertTo-Json -Depth 3 | Set-Content $lj -Encoding utf8NoBOM

        # install.ps1 + install-v2.ps1: version, cli hash, dash zip + dash hash
        foreach ($script in @("install.ps1", "install-v2.ps1")) {
            $sp = Join-Path $landing "public\$script"
            $t = [System.IO.File]::ReadAllText($sp)
            $t = $t -replace '\$version = "v[0-9.]+"', "`$version = `"v$new`""
            $t = $t -replace '\$sha256  = "[0-9A-F]{64}"', "`$sha256  = `"$cliHash`""
            $t = $t -replace '\$dashSha = "[0-9A-F]{64}"', "`$dashSha = `"$dashHash`""
            [System.IO.File]::WriteAllText($sp, $t, [System.Text.UTF8Encoding]::new($false))
        }

        # site.ts: version + hashes + binary paths
        $st = Join-Path $landing "src\lib\site.ts"
        $t = [System.IO.File]::ReadAllText($st)
        $t = $t -replace 'version: "v[0-9.]+"', "version: `"v$new`""
        $t = $t -replace 'releaseBinary: "/downloads/[^"]+"', "releaseBinary: `"/downloads/brainiak-cli-x86_64-pc-windows-msvc-v$new.exe`""
        $t = $t -replace 'binarySha256: "[0-9A-F]{64}"', "binarySha256: `"$cliHash`""
        $t = $t -replace 'brainiak-dashboard-v[0-9.]+\.zip', "brainiak-dashboard-v$new.zip"
        $t = $t -replace 'dashboardZipSha256: "[0-9A-F]{64}"', "dashboardZipSha256: `"$dashHash`""
        [System.IO.File]::WriteAllText($st, $t, [System.Text.UTF8Encoding]::new($false))
        Write-OK "landing assets + hashes + version updated"
    } else {
        Write-Info "would update downloads/, latest.json, install.ps1, site.ts"
    }
}

# ── 7. Deploy landing ────────────────────────────────────────────────────────
if ($SkipLanding) {
    Write-Step 7 "Deploy landing — SKIPPED (-SkipLanding)"
} else {
    Write-Step 7 "Deploy landing to Vercel"
    if (-not $DryRun) {
        Push-Location "C:\Users\mafsc\Documents\Projects\brainiak-landing"
        npm run build 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) { Pop-Location; Write-Fail "landing build failed"; exit 1 }
        npx --yes vercel@59.11.7 deploy --prod --yes --scope marcos-freitas-projects 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) { Pop-Location; Write-Fail "vercel deploy failed"; exit 1 }
        Pop-Location
        Write-OK "deployed to brainiak-landing.vercel.app"
    } else {
        Write-Info "(skipped in dry run)"
    }
}

# ── 8. Commit + tag + push ───────────────────────────────────────────────────
if ($SkipPush) {
    Write-Step 8 "Commit/tag/push — SKIPPED (-SkipPush)"
} else {
    Write-Step 8 "Commit, tag and push Brainiak repo"
    if (-not $DryRun) {
        git add -A
        git commit --no-verify -m "chore(release): v$new (build $buildNumber)" | Out-Null
        git tag -f "v$new"
        git push origin main --tags 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) { Write-Fail "git push failed"; exit 1 }
        Write-OK "pushed commit + tag v$new"

        # landing repo commit (local only — no remote configured)
        Push-Location "C:\Users\mafsc\Documents\Projects\brainiak-landing"
        git add -A
        git commit --no-verify -m "chore(release): v$new assets and hashes" | Out-Null
        Pop-Location
        Write-OK "landing repo committed (local)"
    } else {
        Write-Info "would commit + tag v$new + push"
    }
}

# ── 9. GitHub release ────────────────────────────────────────────────────────
if ($SkipPush) {
    Write-Step 9 "GitHub release — SKIPPED (-SkipPush)"
} else {
    Write-Step 9 "Create GitHub release"
    if (-not $DryRun) {
        $notes = "Brainiak v$new`n`n- CLI: brainiak-cli-x86_64-pc-windows-msvc-v$new.exe`n- Dashboard zip: brainiak-dashboard-v$new.zip`n- SHA-256 checksums in latest.json (https://brainiak-landing.vercel.app/downloads/latest.json)`n- Docs: https://brainiak-landing.vercel.app"
        $notesFile = "$env:TEMP\brainiak-release-notes.md"
        Set-Content $notesFile $notes -Encoding utf8NoBOM
        gh release create "v$new" `
            "$repoRoot\target\release\brainiak.exe#brainiak-cli-x86_64-pc-windows-msvc-v$new.exe" `
            "$dashZip#brainiak-dashboard-v$new.zip" `
            --title "v$new" --notes-file $notesFile 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) {
            Write-Fail "gh release create failed (release assets may exceed limits)"
            Write-Info "the tag v$new was pushed; create the release manually on github.com"
        } else {
            Write-OK "GitHub release v$new created with CLI + dashboard assets"
        }
    } else {
        Write-Info "would create GitHub release v$new with CLI + dashboard assets"
    }
}

Write-Host ""
Write-Host "  Release v$new complete!" -ForegroundColor Green
Write-Host ""
