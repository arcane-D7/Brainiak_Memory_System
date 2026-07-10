# Brainiak MCP Tools — Full Regression Test Script v3
# Tests all 34 tools with detailed output capture for quality evaluation
# Captures full JSON response for each tool, not just summary fields

$token = "1hiov_iHRy3jblnsaqACVkyDv98hv3vWVlK4H8FgJv4"
$baseUrl = "http://127.0.0.1:7748/mcp/rpc"
$headers = @{
    "Authorization" = "Bearer $token"
    "Content-Type" = "application/json"
}
$results = @()
$rawOutputs = @{}

function Call-Tool {
    param([string]$name, [hashtable]$arguments, [int]$timeoutSec = 120)
    $bodyObj = @{
        jsonrpc = "2.0"
        id = 1
        method = "tools/call"
        params = @{
            name = $name
            arguments = $arguments
        }
    }
    $body = $bodyObj | ConvertTo-Json -Depth 5 -Compress
    try {
        $r = Invoke-RestMethod -Uri $baseUrl -Method POST -Headers $headers -Body $body -TimeoutSec $timeoutSec
        if ($r.result -and $r.result.content -and $r.result.content[0].text) {
            $parsed = $r.result.content[0].text | ConvertFrom-Json
            $rawOutputs[$name] = $parsed | ConvertTo-Json -Depth 10
            return $parsed
        }
        $rawOutputs[$name] = @{ error = "no content" } | ConvertTo-Json
        return @{ ok = $false; error = "no content" }
    } catch {
        $rawOutputs[$name] = @{ error = $_.Exception.Message } | ConvertTo-Json
        return @{ ok = $false; error = $_.Exception.Message }
    }
}

function Get-Field {
    param($obj, [string]$field)
    if ($obj -and $obj.PSObject.Properties.Name -contains $field) {
        return $obj.$field
    }
    return $null
}

# ── 1. get_workspace_orientation ──
Write-Host "=== 1. get_workspace_orientation ===" -ForegroundColor Cyan
$r = Call-Tool "get_workspace_orientation" @{ workspace_id = "brainiak-test" }
$d = $r.data
$expCount = if ($d.exported_symbols) { $d.exported_symbols.Count } else { 0 }
$topCount = if ($d.top_files) { $d.top_files.Count } else { 0 }
$hubCount = if ($d.hub_files) { $d.hub_files.Count } else { 0 }
Write-Host "ok=$($r.ok) total_files=$($d.total_files) total_symbols=$($d.total_symbols) project_id=$($d.project_id) exported_symbols=$expCount top_files=$topCount hub_files=$hubCount"
$results += [PSCustomObject]@{ Num=1; Tool="get_workspace_orientation"; Ok=$r.ok; Details="total_files=$($d.total_files) total_symbols=$($d.total_symbols) project_id=$($d.project_id) exported_symbols=$expCount top_files=$topCount hub_files=$hubCount" }

# ── 2. prepare_context_pack ──
Write-Host "=== 2. prepare_context_pack ===" -ForegroundColor Cyan
$r = Call-Tool "prepare_context_pack" @{ workspace_id = "brainiak-test"; task = "implementar um novo comando CLI para listar memorias por projeto" }
$d = $r.data
$snipCount = if ($d.snippets) { $d.snippets.Count } else { 0 }
Write-Host "ok=$($r.ok) snippets=$snipCount"
$results += [PSCustomObject]@{ Num=2; Tool="prepare_context_pack"; Ok=$r.ok; Details="ok=$($d.ok) snippets=$snipCount" }

# ── 3. search_workspace ──
Write-Host "=== 3. search_workspace ===" -ForegroundColor Cyan
$r = Call-Tool "search_workspace" @{ workspace_id = "brainiak-test"; query = "ToolRegistry"; limit = 5 }
$d = $r.data
$resCount = if ($d.results) { $d.results.Count } else { 0 }
Write-Host "ok=$($r.ok) results=$resCount search_method=$($d.search_method)"
$results += [PSCustomObject]@{ Num=3; Tool="search_workspace"; Ok=$r.ok; Details="results=$resCount search_method=$($d.search_method)" }

# ── 4. find_symbol ──
Write-Host "=== 4. find_symbol ===" -ForegroundColor Cyan
$r = Call-Tool "find_symbol" @{ workspace_id = "brainiak-test"; symbol = "ToolRegistry" }
$d = $r.data
$matchCount = if ($d.matches) { $d.matches.Count } else { 0 }
Write-Host "ok=$($r.ok) matches=$matchCount"
$results += [PSCustomObject]@{ Num=4; Tool="find_symbol"; Ok=$r.ok; Details="matches=$matchCount" }

# ── 5. find_file_by_intent ──
Write-Host "=== 5. find_file_by_intent ===" -ForegroundColor Cyan
$r = Call-Tool "find_file_by_intent" @{ workspace_id = "brainiak-test"; intent = "ferramentas MCP de busca de memoria" }
$d = $r.data
$fileCount = if ($d.results) { $d.results.Count } else { 0 }
$firstPath = if ($d.results -and $d.results.Count -gt 0) { Split-Path $d.results[0].path -Leaf } else { "" }
$firstScore = if ($d.results -and $d.results.Count -gt 0) { $d.results[0].score } else { "" }
Write-Host "ok=$($r.ok) files=$fileCount first=$firstPath score=$firstScore"
$results += [PSCustomObject]@{ Num=5; Tool="find_file_by_intent"; Ok=$r.ok; Details="files=$fileCount first_path=$firstPath first_score=$firstScore" }

# ── 6. get_related_tests ──
Write-Host "=== 6. get_related_tests ===" -ForegroundColor Cyan
$r = Call-Tool "get_related_tests" @{ workspace_id = "brainiak-test"; target = "registry" }
$d = $r.data
$testCount = if ($d.tests) { $d.tests.Count } else { 0 }
Write-Host "ok=$($r.ok) tests=$testCount"
$results += [PSCustomObject]@{ Num=6; Tool="get_related_tests"; Ok=$r.ok; Details="tests=$testCount" }

# ── 7. find_symbol_references ──
Write-Host "=== 7. find_symbol_references ===" -ForegroundColor Cyan
$r = Call-Tool "find_symbol_references" @{ workspace_id = "brainiak-test"; symbol = "ToolRegistry" }
$d = $r.data
$refCount = if ($d.refs) { $d.refs.Count } else { 0 }
Write-Host "ok=$($r.ok) refs=$refCount"
$results += [PSCustomObject]@{ Num=7; Tool="find_symbol_references"; Ok=$r.ok; Details="refs=$refCount" }

# ── 8. search_workspace_memory ──
Write-Host "=== 8. search_workspace_memory ===" -ForegroundColor Cyan
$r = Call-Tool "search_workspace_memory" @{ workspace_id = "brainiak-test"; query = "decisao de arquitetura do sistema de memoria" }
$d = $r.data
$epCount = if ($d.episodes) { $d.episodes.Count } else { 0 }
Write-Host "ok=$($r.ok) episodes=$epCount"
$results += [PSCustomObject]@{ Num=8; Tool="search_workspace_memory"; Ok=$r.ok; Details="episodes=$epCount" }

# ── 9. search_global_knowledge ──
Write-Host "=== 9. search_global_knowledge ===" -ForegroundColor Cyan
$r = Call-Tool "search_global_knowledge" @{ query = "padrao de implementacao de tools MCP" }
$d = $r.data
$resCount = if ($d.results) { $d.results.Count } else { 0 }
Write-Host "ok=$($r.ok) results=$resCount"
$results += [PSCustomObject]@{ Num=9; Tool="search_global_knowledge"; Ok=$r.ok; Details="results=$resCount" }

# ── 10. record_memory_event ──
Write-Host "=== 10. record_memory_event ===" -ForegroundColor Cyan
$r = Call-Tool "record_memory_event" @{ content = "Teste de regressao MCP v3 - evento de teste"; event_type = "observation"; sensitivity = "public" }
$d = $r.data
Write-Host "ok=$($r.ok) event_id=$($d.event_id)"
$results += [PSCustomObject]@{ Num=10; Tool="record_memory_event"; Ok=$r.ok; Details="event_id=$($d.event_id)" }

# ── 11. consolidate_memory ──
Write-Host "=== 11. consolidate_memory ===" -ForegroundColor Cyan
$r = Call-Tool "consolidate_memory" @{ dry_run = $true; limit = 10 }
$d = $r.data
Write-Host "ok=$($r.ok) consolidated=$($d.consolidated) events_processed=$($d.events_processed) facts_created=$($d.facts_created)"
$results += [PSCustomObject]@{ Num=11; Tool="consolidate_memory"; Ok=$r.ok; Details="consolidated=$($d.consolidated) events_processed=$($d.events_processed) facts_created=$($d.facts_created)" }

# ── 12. outline_module ──
Write-Host "=== 12. outline_module ===" -ForegroundColor Cyan
$r = Call-Tool "outline_module" @{ workspace_id = "brainiak-test"; file_path = "crates/brainiak-mcp/src/lib.rs"; max_depth = 3 }
$d = $r.data
$nodeCount = if ($d.outline_nodes) { $d.outline_nodes.Count } else { 0 }
Write-Host "ok=$($r.ok) outline_nodes=$nodeCount"
$results += [PSCustomObject]@{ Num=12; Tool="outline_module"; Ok=$r.ok; Details="outline_nodes=$nodeCount" }

# ── 13. replace_ast_node ──
Write-Host "=== 13. replace_ast_node ===" -ForegroundColor Cyan
$testFile = "_mcp_test_replace.rs"
Set-Content -Path "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\$testFile" -Value "fn test_fn() -> u32 { 1 }`n"
$r = Call-Tool "replace_ast_node" @{ workspace_id = "brainiak-test"; file_path = $testFile; node_kind = "function"; node_name = "test_fn"; replacement = "fn test_fn() -> u32 { 42 }" }
$d = $r.data
Write-Host "ok=$($r.ok) patched=$($d.patched)"
$results += [PSCustomObject]@{ Num=13; Tool="replace_ast_node"; Ok=$r.ok; Details="patched=$($d.patched)" }
Remove-Item "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\$testFile" -Force -ErrorAction SilentlyContinue

# ── 14. insert_class_method ──
Write-Host "=== 14. insert_class_method ===" -ForegroundColor Cyan
$testFile2 = "_mcp_test_insert.rs"
Set-Content -Path "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\$testFile2" -Value "struct TestStruct`n`nimpl TestStruct {`n    fn existing_method(&self) {}`n}`n"
$r = Call-Tool "insert_class_method" @{ workspace_id = "brainiak-test"; file_path = $testFile2; class_name = "TestStruct"; method_code = "    pub fn new_method(&self) -> u32 { 42 }"; position = "end_of_class" }
$d = $r.data
Write-Host "ok=$($r.ok) inserted=$($d.inserted) error=$($d.error)"
$results += [PSCustomObject]@{ Num=14; Tool="insert_class_method"; Ok=$r.ok; Details="inserted=$($d.inserted) error=$($d.error)" }
Remove-Item "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\$testFile2" -Force -ErrorAction SilentlyContinue

# ── 15. preview_patch ──
Write-Host "=== 15. preview_patch ===" -ForegroundColor Cyan
$patch = "--- a/_mcp_test_patch.rs`n+++ b/_mcp_test_patch.rs`n@@ -1 +1 @@`n-fn test() -> u32 { 1 }`n+fn test() -> u32 { 42 }`n"
$r = Call-Tool "preview_patch" @{ workspace_id = "brainiak-test"; patch = $patch }
$d = $r.data
$hcCount = if ($d.suggested_health_checks) { $d.suggested_health_checks.Count } else { 0 }
Write-Host "ok=$($r.ok) staging_id=$($d.staging_id) suggested_health_checks=$hcCount"
$results += [PSCustomObject]@{ Num=15; Tool="preview_patch"; Ok=$r.ok; Details="staging_id=$($d.staging_id) suggested_health_checks=$hcCount" }

# ── 16. read_file ──
Write-Host "=== 16. read_file ===" -ForegroundColor Cyan
$r = Call-Tool "read_file" @{ workspace_id = "brainiak-test"; file_path = "build-meta.json"; offset = 0; limit = 5 }
$d = $r.data
Write-Host "ok=$($r.ok) lines_read=$($d.lines_read) total_lines=$($d.total_lines)"
$results += [PSCustomObject]@{ Num=16; Tool="read_file"; Ok=$r.ok; Details="lines_read=$($d.lines_read) total_lines=$($d.total_lines)" }

# ── 17. write_file ──
Write-Host "=== 17. write_file ===" -ForegroundColor Cyan
$r = Call-Tool "write_file" @{ workspace_id = "brainiak-test"; file_path = "_mcp_test_write.md"; content = "# Teste`nescrevendo conteudo de teste"; create_if_missing = $true }
$d = $r.data
Write-Host "ok=$($r.ok) written=$($d.written) bytes_written=$($d.bytes_written)"
$results += [PSCustomObject]@{ Num=17; Tool="write_file"; Ok=$r.ok; Details="written=$($d.written) bytes_written=$($d.bytes_written)" }
Remove-Item "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\_mcp_test_write.md" -Force -ErrorAction SilentlyContinue

# ── 18. apply_patch ──
Write-Host "=== 18. apply_patch ===" -ForegroundColor Cyan
Set-Content -Path "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\_mcp_test_apply.rs" -Value "fn test() -> u32 { 1 }`n"
$patch18 = "--- a/_mcp_test_apply.rs`n+++ b/_mcp_test_apply.rs`n@@ -1 +1 @@`n-fn test() -> u32 { 1 }`n+fn test() -> u32 { 42 }`n"
# Step 1: preview
$r18a = Call-Tool "preview_patch" @{ workspace_id = "brainiak-test"; patch = $patch18 }
$stagingId = $r18a.data.staging_id
Write-Host "  preview: ok=$($r18a.ok) staging_id=$stagingId"
# Step 2: health check
$r18b = Call-Tool "run_health_checks" @{ workspace_id = "brainiak-test"; task_id = "test-apply-v3"; staging_id = $stagingId } 120
$healthToken = $r18b.data.health_token
Write-Host "  health: ok=$($r18b.ok) all_pass=$($r18b.data.all_pass) health_token=$healthToken"
# Step 3: apply
$r18c = Call-Tool "apply_patch" @{ workspace_id = "brainiak-test"; file_path = "_mcp_test_apply.rs"; patch = $patch18; staging_id = $stagingId; health_token = $healthToken }
$d18 = $r18c.data
Write-Host "  apply: ok=$($r18c.ok) applied=$($d18.applied) promoted=$($d18.promoted)"
$results += [PSCustomObject]@{ Num=18; Tool="apply_patch"; Ok=$r18c.ok; Details="applied=$($d18.applied) promoted=$($d18.promoted)" }
Remove-Item "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\_mcp_test_apply.rs" -Force -ErrorAction SilentlyContinue

# ── 19. run_health_checks ──
Write-Host "=== 19. run_health_checks ===" -ForegroundColor Cyan
$r = Call-Tool "run_health_checks" @{ workspace_id = "brainiak-test"; task_id = "test-health-v3"; cwd = "." } 120
$d = $r.data
Write-Host "ok=$($r.ok) all_pass=$($d.all_pass) health_token=$($d.health_token)"
$results += [PSCustomObject]@{ Num=19; Tool="run_health_checks"; Ok=$r.ok; Details="all_pass=$($d.all_pass) health_token=$($d.health_token)" }

# ── 20. parse_compiler_output ──
Write-Host "=== 20. parse_compiler_output ===" -ForegroundColor Cyan
$compilerOutput = "error[E0599]: no method named 'nonexistent' found for struct 'Foo' in the current model`n  --> src/main.rs:10:5`n   |`n10 |     foo.nonexistent();`n   |     ^^^^^^^^^^^^^^^^ method not found"
$r = Call-Tool "parse_compiler_output" @{ workspace_id = "brainiak-test"; output = $compilerOutput }
$d = $r.data
$diagCount = if ($d.diagnostics) { $d.diagnostics.Count } else { 0 }
Write-Host "ok=$($r.ok) diagnostics=$diagCount tool=$($d.tool)"
$results += [PSCustomObject]@{ Num=20; Tool="parse_compiler_output"; Ok=$r.ok; Details="diagnostics=$diagCount tool=$($d.tool)" }

# ── 21. terminal_run ──
Write-Host "=== 21. terminal_run ===" -ForegroundColor Cyan
$r = Call-Tool "terminal_run" @{ command = "echo hello world" }
$d = $r.data
Write-Host "ok=$($r.ok) exit_code=$($d.exit_code) stdout=$($d.stdout)"
$results += [PSCustomObject]@{ Num=21; Tool="terminal_run"; Ok=$r.ok; Details="exit_code=$($d.exit_code) stdout=$($d.stdout)" }

# ── 22. terminal_output ──
Write-Host "=== 22. terminal_output ===" -ForegroundColor Cyan
$sid = $r.data.session_id
$r2 = Call-Tool "terminal_output" @{ session_id = $sid }
$d = $r2.data
$lineCount = if ($d.lines) { $d.lines.Count } else { 0 }
Write-Host "ok=$($r2.ok) lines=$lineCount completed=$($d.completed)"
$results += [PSCustomObject]@{ Num=22; Tool="terminal_output"; Ok=$r2.ok; Details="lines=$lineCount completed=$($d.completed)" }

# ── 23. terminal_list ──
Write-Host "=== 23. terminal_list ===" -ForegroundColor Cyan
$r = Call-Tool "terminal_list" @{}
$d = $r.data
$sessCount = if ($d) { $d.Count } else { 0 }
Write-Host "ok=$($r.ok) sessions=$sessCount"
$results += [PSCustomObject]@{ Num=23; Tool="terminal_list"; Ok=$r.ok; Details="sessions=$sessCount" }

# ── 24. terminal_stop ──
Write-Host "=== 24. terminal_stop ===" -ForegroundColor Cyan
$runningSession = $d | Where-Object { $_.running -eq $true } | Select-Object -First 1
if ($runningSession) {
    $r = Call-Tool "terminal_stop" @{ session_id = $runningSession.session_id }
    $d = $r.data
    Write-Host "ok=$($r.ok) stopped=$($d.message)"
    $results += [PSCustomObject]@{ Num=24; Tool="terminal_stop"; Ok=$r.ok; Details="session=$($runningSession.session_id) msg=$($d.message)" }
} else {
    Write-Host "ok=true (no running sessions to stop — skipped)"
    $results += [PSCustomObject]@{ Num=24; Tool="terminal_stop"; Ok=$true; Details="no running sessions to stop" }
}

# ── 25. list_subagents ──
Write-Host "=== 25. list_subagents ===" -ForegroundColor Cyan
$r = Call-Tool "list_subagents" @{ workspace_id = "brainiak-test" }
$d = $r.data
$subCount = if ($d.subagents) { $d.subagents.Count } else { 0 }
Write-Host "ok=$($r.ok) subagents=$subCount"
$results += [PSCustomObject]@{ Num=25; Tool="list_subagents"; Ok=$r.ok; Details="subagents=$subCount" }

# ── 26. search_event_memory ──
Write-Host "=== 26. search_event_memory ===" -ForegroundColor Cyan
$r = Call-Tool "search_event_memory" @{ workspace_id = "brainiak-test" }
$d = $r.data
$evCount = if ($d.events) { $d.events.Count } else { 0 }
Write-Host "ok=$($r.ok) events=$evCount"
$results += [PSCustomObject]@{ Num=26; Tool="search_event_memory"; Ok=$r.ok; Details="events=$evCount" }

# ── 27. upsert_memory_event ──
Write-Host "=== 27. upsert_memory_event ===" -ForegroundColor Cyan
$r = Call-Tool "upsert_memory_event" @{ workspace_id = "brainiak-test"; content = "Evento de teste interno - regressao v3" }
$d = $r.data
Write-Host "ok=$($r.ok) event_id=$($d.event_id) upserted=$($d.upserted)"
$results += [PSCustomObject]@{ Num=27; Tool="upsert_memory_event"; Ok=$r.ok; Details="event_id=$($d.event_id) upserted=$($d.upserted)" }

# ── 28. run_doctor ──
Write-Host "=== 28. run_doctor ===" -ForegroundColor Cyan
$r = Call-Tool "run_doctor" @{}
$d = $r.data
$checkCount = if ($d.checks) { $d.checks.Count } else { 0 }
Write-Host "ok=$($r.ok) status=$($d.status) checks=$checkCount"
$results += [PSCustomObject]@{ Num=28; Tool="run_doctor"; Ok=$r.ok; Details="status=$($d.status) checks=$checkCount" }

# ── 29. search_audit_log ──
Write-Host "=== 29. search_audit_log ===" -ForegroundColor Cyan
$r = Call-Tool "search_audit_log" @{}
$d = $r.data
$auditCount = if ($d.events) { $d.events.Count } else { 0 }
Write-Host "ok=$($r.ok) events=$auditCount"
$results += [PSCustomObject]@{ Num=29; Tool="search_audit_log"; Ok=$r.ok; Details="events=$auditCount" }

# ── 30. configure_subagent ──
Write-Host "=== 30. configure_subagent ===" -ForegroundColor Cyan
$r = Call-Tool "configure_subagent" @{ workspace_id = "brainiak-test"; profile_id = "test-profile-regression-v3" }
$d = $r.data
Write-Host "ok=$($r.ok) configured=$($d.configured) installed=$($d.installed)"
$results += [PSCustomObject]@{ Num=30; Tool="configure_subagent"; Ok=$r.ok; Details="configured=$($d.configured) installed=$($d.installed)" }

# ── 31. run_backup ──
Write-Host "=== 31. run_backup ===" -ForegroundColor Cyan
$r = Call-Tool "run_backup" @{ workspace_id = "brainiak-test" }
$d = $r.data
Write-Host "ok=$($r.ok) backup_id=$($d.backup_id) bytes=$($d.bytes)"
$results += [PSCustomObject]@{ Num=31; Tool="run_backup"; Ok=$r.ok; Details="backup_id=$($d.backup_id) bytes=$($d.bytes)" }

# ── 32. list_backups ──
Write-Host "=== 32. list_backups ===" -ForegroundColor Cyan
$r = Call-Tool "list_backups" @{ workspace_id = "brainiak-test" }
$d = $r.data
$backupCount = if ($d.backups) { $d.backups.Count } else { 0 }
Write-Host "ok=$($r.ok) backups=$backupCount"
$results += [PSCustomObject]@{ Num=32; Tool="list_backups"; Ok=$r.ok; Details="backups=$backupCount" }

# ── 33. git_status ──
Write-Host "=== 33. git_status ===" -ForegroundColor Cyan
$r = Call-Tool "git_status" @{}
$d = $r.data
Write-Host "ok=$($r.ok) branch=$($d.branch) is_dirty=$($d.is_dirty)"
$results += [PSCustomObject]@{ Num=33; Tool="git_status"; Ok=$r.ok; Details="branch=$($d.branch) is_dirty=$($d.is_dirty)" }

# ── 34. search_conversations ──
Write-Host "=== 34. search_conversations ===" -ForegroundColor Cyan
$r = Call-Tool "search_conversations" @{ workspace_id = "brainiak-test"; query = "ToolRegistry" }
$d = $r.data
$convCount = if ($d.results) { $d.results.Count } else { 0 }
Write-Host "ok=$($r.ok) results=$convCount"
$results += [PSCustomObject]@{ Num=34; Tool="search_conversations"; Ok=$r.ok; Details="results=$convCount" }

# ── Summary ──
Write-Host "`n=== SUMMARY ===" -ForegroundColor Yellow
$pass = ($results | Where-Object { $_.Ok -eq $true }).Count
$fail = ($results | Where-Object { $_.Ok -ne $true }).Count
Write-Host "PASS: $pass / 34"
Write-Host "FAIL: $fail / 34"
Write-Host ""
$results | ForEach-Object { Write-Host "  $($_.Num). $($_.Tool): $(if ($_.Ok) { 'PASS' } else { 'FAIL' }) — $($_.Details)" }

# Save results
$results | ConvertTo-Json -Depth 3 | Out-File "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\audits\mcp-test-results-v3.json"
Write-Host "`nResults saved to audits/mcp-test-results-v3.json"

# Save raw outputs for quality evaluation
$rawOutputs | ConvertTo-Json -Depth 10 | Out-File "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\audits\mcp-test-raw-outputs-v3.json"
Write-Host "Raw outputs saved to audits/mcp-test-raw-outputs-v3.json"
