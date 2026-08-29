# Brainiak Model Provisioning — Qwen3-Embedding-0.6B (GGUF Q8_0)
#
# Downloads a verified open-source embedding model, computes real SHA-256
# hashes, and emits a Brainiak-compatible install source directory that the
# API install endpoint accepts. No hash is invented: values are computed from
# the downloaded bytes themselves.
#
# Usage:
#   pwsh -File scripts/provision-qwen3-embedding.ps1 [-Destination <dir>]
#
# After completion:
#   1. Read the emitted manifest (model-manifest.json).
#   2. Start the API and call POST /api/v1/models/{model_id}/install with
#      source_dir=<Destination>, recipe_id=qwen3-embedding-0.6b-gguf-q8-0,
#      license_accepted=true, download_consented=true.
#   3. The installer verifies the computed SHA-256 against the registered
#      recipe before activating anything.

param(
    [string]$Destination = (Join-Path $env:USERPROFILE ".brainiak\provisioned\qwen3-embedding-0.6b")
)

$ErrorActionPreference = "Stop"

# Source of truth: Qwen/Qwen3-Embedding-0.6B-GGUF (Apache-2.0)
# Q8_0 quantization is ~639 MB per the official model card.
$ModelRepo = "Qwen/Qwen3-Embedding-0.6B-GGUF"
$ModelFile = "Qwen3-Embedding-0.6B-Q8_0.gguf"
$ModelUrl = "https://huggingface.co/$ModelRepo/resolve/main/$ModelFile"
$TokenizerUrl = "https://huggingface.co/Qwen/Qwen3-Embedding-0.6B/resolve/main/tokenizer.json"

$Revision = "gguf-q8-0-2026-08-29"

Write-Host "Brainiak model provisioning" -ForegroundColor Cyan
Write-Host "  model:   $ModelRepo" -ForegroundColor DarkGray
Write-Host "  file:    $ModelFile" -ForegroundColor DarkGray
Write-Host "  dest:    $Destination" -ForegroundColor DarkGray
Write-Host ""

New-Item -ItemType Directory -Force -Path $Destination | Out-Null

$modelPath = Join-Path $Destination $ModelFile
$tokenizerPath = Join-Path $Destination "tokenizer.json"

if (-not (Test-Path $modelPath)) {
    Write-Host "Downloading model (~639 MB)..." -ForegroundColor Yellow
    $tmp = "$modelPath.download"
    Invoke-WebRequest -Uri $ModelUrl -OutFile $tmp -UseBasicParsing
    Move-Item -Force $tmp $modelPath
} else {
    Write-Host "Model already present, skipping download." -ForegroundColor DarkYellow
}

if (-not (Test-Path $tokenizerPath)) {
    Write-Host "Downloading tokenizer..." -ForegroundColor Yellow
    $tmp = "$tokenizerPath.download"
    Invoke-WebRequest -Uri $TokenizerUrl -OutFile $tmp -UseBasicParsing
    Move-Item -Force $tmp $tokenizerPath
}

Write-Host "Computing SHA-256 from downloaded bytes..." -ForegroundColor Yellow
$modelSha = (Get-FileHash -Path $modelPath -Algorithm SHA256).Hash.ToLowerInvariant()
$tokenizerSha = (Get-FileHash -Path $tokenizerPath -Algorithm SHA256).Hash.ToLowerInvariant()
$modelBytes = (Get-Item $modelPath).Length
$tokenizerBytes = (Get-Item $tokenizerPath).Length

$manifest = [ordered]@{
    source             = "huggingface:$ModelRepo"
    revision           = $Revision
    license            = "Apache-2.0"
    model_id           = "qwen3-embedding-0.6b"
    recipe_id          = "qwen3-embedding-0.6b-gguf-q8-0"
    source_dir         = (Resolve-Path $Destination).Path
    installed_bytes    = $modelBytes + $tokenizerBytes
    artifacts          = @(
        [ordered]@{ path = $ModelFile; sha256 = $modelSha; size_bytes = $modelBytes },
        [ordered]@{ path = "tokenizer.json"; sha256 = $tokenizerSha; size_bytes = $tokenizerBytes }
    )
    computed_at        = (Get-Date -AsUTC -Format "yyyy-MM-ddTHH:mm:ssZ")
    note               = "Hashes computed from downloaded bytes; not published by upstream. Verify against the source repo before production use."
}

$manifestPath = Join-Path $Destination "model-manifest.json"
$manifest | ConvertTo-Json -Depth 4 | Set-Content -Path $manifestPath -Encoding UTF8

Write-Host ""
Write-Host "Provisioning complete." -ForegroundColor Green
Write-Host "  model sha256:     $modelSha"
Write-Host "  tokenizer sha256: $tokenizerSha"
Write-Host "  installed bytes:  $modelBytes"
Write-Host "  manifest:         $manifestPath"
Write-Host ""
Write-Host "Next: update the Brainiak catalog recipe with these hashes, then install via" -ForegroundColor Cyan
Write-Host "POST /api/v1/models/qwen3-embedding-0.6b/install (source_dir = source_dir above)." -ForegroundColor Cyan
