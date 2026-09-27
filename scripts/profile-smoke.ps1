[CmdletBinding()]
param(
    [Parameter(Mandatory)] [ValidateSet("full", "core", "memory", "mcp", "gateway")] [string]$Profile,
    [Parameter(Mandatory)] [string]$Binary,
    [string]$FixturePath = "tests/fixtures/profile-smoke/$Profile.json",
    [string]$OutputPath = ""
)

$ErrorActionPreference = "Stop"
$fixture = Get-Content -Raw -LiteralPath $FixturePath | ConvertFrom-Json
$result = [ordered]@{
    profile = $Profile
    binary = (Resolve-Path -LiteralPath $Binary).Path
    timestamp = [DateTime]::UtcNow.ToString("o")
    checks = @()
    passed = $true
}

function Invoke-ProfileCommand {
    param([string[]]$Arguments, [bool]$ExpectedSuccess, [string]$Name)
    $output = & $Binary @Arguments 2>&1 | Out-String
    $exitCode = $LASTEXITCODE
    $success = ($exitCode -eq 0) -eq $ExpectedSuccess
    $result.checks += [ordered]@{
        name = $Name
        command = ($Arguments -join " ")
        exit_code = $exitCode
        expected_success = $ExpectedSuccess
        passed = $success
        output = $output.Trim()
    }
    if (-not $success) { $result.passed = $false }
    return $output
}

$help = Invoke-ProfileCommand -Arguments @("--help") -ExpectedSuccess $true -Name "help"
if ($help -notmatch [regex]::Escape($fixture.marker)) {
    $result.passed = $false
    $result.checks += [ordered]@{ name = "profile-marker"; passed = $false; detail = "Missing marker '$($fixture.marker)'" }
}

foreach ($command in $fixture.required_commands | Where-Object { $_ -ne "--help" }) {
    Invoke-ProfileCommand -Arguments @($command, "--help") -ExpectedSuccess $true -Name "required:$command" | Out-Null
}
foreach ($command in $fixture.forbidden_commands) {
    Invoke-ProfileCommand -Arguments @($command, "--help") -ExpectedSuccess $false -Name "forbidden:$command" | Out-Null
}

if ([string]::IsNullOrWhiteSpace($OutputPath)) {
    $OutputPath = "profile-$Profile-smoke.json"
}
$result | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $OutputPath -Encoding utf8
if (-not $result.passed) { exit 1 }
Write-Host "Profile smoke passed: $Profile" -ForegroundColor Green
exit 0
