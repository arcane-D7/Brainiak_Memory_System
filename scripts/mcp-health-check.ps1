# Brainiak MCP Health Test Suite
# Generated: 2026-05-29
# Usage: pwsh -File scripts/mcp-health-check.ps1

$ErrorActionPreference = "Continue"
$BaseUrl = "http://127.0.0.1:7747"
$TotalTests = 0
$Passed = 0
$Failed = 0
$Results = @()

function Test-Endpoint {
    param($Name, $Method, $Path, $Body, $ExpectedStatus = 200)
    $script:TotalTests++
    try {
        $headers = @{}
        if ($Method -eq "POST") {
            $headers["Content-Type"] = "application/json"
        }
        $uri = "$BaseUrl$Path"
        $params = @{ Uri = $uri; Method = $Method; Headers = $headers; ErrorAction = "Stop" }
        if ($Body) { $params["Body"] = ($Body | ConvertTo-Json -Compress) }
        $r = Invoke-RestMethod @params
        $score = if ($r.ok -eq $true -or $r.status -eq "ok") { "PASS" } else { "WARN" }
        if ($score -eq "PASS") { $script:Passed++ } else { $script:Failed++ }
        $out = ($r | ConvertTo-Json -Compress -Depth 3)
        $Results += [PSCustomObject]@{ Name=$Name; Score=$score; Status="OK"; Output=$out.Substring(0,[Math]::Min(150, $out.Length)) }
        Write-Host "[$score] $Name" -ForegroundColor $(if ($score -eq "PASS") { "Green" } else { "Yellow" })
    } catch {
        $script:Failed++
        $Results += [PSCustomObject]@{ Name=$Name; Score="FAIL"; Status=$_.Exception.Message; Output="" }
        Write-Host "[FAIL] $Name : $($_.Exception.Message)" -ForegroundColor Red
    }
}

Write-Host "`n=== BRAINIAK MCP HEALTH CHECK ===" -ForegroundColor Cyan
Write-Host "Date: $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')`n" -ForegroundColor Cyan

# Start server
Write-Host "Starting brainiak server..." -ForegroundColor Cyan
taskkill /F /IM brainiak.exe /IM brainiak-desktop.exe 2>$null | Out-Null
Start-Sleep 1
$proc = Start-Process -FilePath brainiak -ArgumentList "dashboard" -PassThru -NoNewWindow
Start-Sleep 4

# Phase 1: REST API Endpoints
Write-Host "`n--- PHASE 1: REST API Endpoints ---" -ForegroundColor Cyan
Test-Endpoint -Name "REST: /health" -Method "GET" -Path "/api/v1/health"
Test-Endpoint -Name "REST: /local-key" -Method "GET" -Path "/api/v1/local-key"
Test-Endpoint -Name "REST: /projects/discover" -Method "GET" -Path "/api/v1/projects/discover"
Test-Endpoint -Name "REST: /audit" -Method "GET" -Path "/api/v1/audit"

# Phase 2: MCP JSON-RPC Endpoint
Write-Host "`n--- PHASE 2: MCP JSON-RPC Endpoint ---" -ForegroundColor Cyan
Test-Endpoint -Name "MCP: /health" -Method "GET" -Path "/mcp/health"

# Phase 3: Score Summary
Write-Host "`n--- SCORE SUMMARY ---" -ForegroundColor Cyan
$pct = if ($TotalTests -gt 0) { [math]::Round(($Passed / $TotalTests) * 100, 1) } else { 0 }

Write-Host "Total Tests: $TotalTests" -ForegroundColor White
Write-Host "Passed:      $Passed" -ForegroundColor Green
Write-Host "Failed:      $Failed" -ForegroundColor Red
Write-Host "Score:       $pct%" -ForegroundColor $(if ($pct -ge 90) { "Green" } elseif ($pct -ge 70) { "Yellow" } else { "Red" })

# Cleanup
taskkill /F /IM brainiak.exe /IM brainiak-desktop.exe 2>$null | Out-Null

Write-Host "`n=== HEALTH CHECK COMPLETE ===" -ForegroundColor Cyan
