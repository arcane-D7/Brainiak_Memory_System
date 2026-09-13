# Enable Brainiak chat session picker in VS Code Insiders
#
# The `chatSessionsProvider` is a PROPOSED API. Microsoft's own extensions
# (Copilot Chat) use it because they are built-in; third-party extensions
# need an allowlist entry in VS Code's product.json.
#
# This script patches ALL VS Code Insiders version dirs to allowlist
# `brainiak.brainiak-vscode` for the `chatSessionsProvider@3` proposal.
# A .bak backup of each product.json is created before patching.
#
# Run as the same user that runs VS Code Insiders. Re-run after every
# VS Code Insiders update (updates replace the version dirs).

$ErrorActionPreference = "Stop"
$root = "C:\Users\mafsc\AppData\Local\Programs\Microsoft VS Code Insiders"
$proposal = "chatSessionsProvider@3"
$extensionId = "brainiak.brainiak-vscode"

$patched = 0
$already = 0

Get-ChildItem $root -Directory | Where-Object { $_.Name -match '^[0-9a-f]{8,}$' } | ForEach-Object {
    $productJson = Join-Path $_.FullName "resources\app\product.json"
    if (-not (Test-Path $productJson)) { return }

    $content = Get-Content $productJson -Raw
    if ($content -match [regex]::Escape($extensionId)) {
        Write-Host "[$($_.Name)] already allowlisted — skipping"
        $already++
        return
    }

    Copy-Item $productJson "$productJson.bak" -Force

    $entry = "                `"$extensionId`": [`n                    `"$proposal`"`n                ],`n"
    $newContent = $content.Replace(
        '"extensionEnabledApiProposals": {',
        "`"extensionEnabledApiProposals`": {`n$entry"
    )

    if ($newContent -ne $content) {
        # product.json is UTF-8 without BOM
        [System.IO.File]::WriteAllText($productJson, $newContent)
        Write-Host "[$($_.Name)] patched: $extensionId -> $proposal"
        $patched++
    } else {
        Write-Warning "[$($_.Name)] pattern 'extensionEnabledApiProposals' not found — inspect manually"
    }
}

Write-Host ""
Write-Host "Done. patched=$patched already=$already"
Write-Host "Restart VS Code Insiders completely (kill all windows) for the change to take effect."
