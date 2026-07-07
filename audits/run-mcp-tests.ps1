# Brainiak MCP Tools — Full Regression Test Script
# Runs all 34 tools and outputs results as JSON

$token = "1hiov_iHRy3jblnsaqACVkyDv98hv3vWVlK4H8FgJv4"
$baseUrl = "http://127.0.0.1:7748/mcp/rpc"
$headers = @{
    "Authorization" = "Bearer $token"
    "Content-Type" = "application/json"
}
$results = @()

function Call-McpTool {
    param([string]$toolName, [string]$argumentsJson, [int]$timeoutSec = 30)
    $body = @"
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"$toolName","arguments":$argumentsJson}}
"@
    try {
        $r = Invoke-RestMethod -Uri $baseUrl -Method POST -Headers $headers -Body $body -TimeoutSec $timeoutSec
        return $r
    } catch {
        return @{ error = $_.Exception.Message }
    }
}

function Extract-ToolResult {
    param($response)
    if ($response.error) { return @{ ok = $false; error = $response.error } }
    if ($response.result -and $response.result.content -and $response.result.content[0].text) {
        try {
            $parsed = $response.result.content[0].text | ConvertFrom-Json
            return $parsed
        } catch {
            return @{ ok = $false; raw = $response.result.content[0].text }
        }
    }
    return @{ ok = $false; error = "no content" }
}

# ── 1. get_workspace_orientation ──
Write-Host "=== Tool 1: get_workspace_orientation ===" -ForegroundColor Cyan
$r1 = Call-McpTool "get_workspace_orientation" '{"workspace_id":"brainiak-test"}'
$p1 = Extract-ToolResult $r1
Write-Host "ok=$($p1.ok) total_files=$($p1.data.total_files) total_symbols=$($p1.data.total_symbols) project_id=$($p1.data.project_id) exported_symbols=$($p1.data.exported_symbols.Count) top_files=$($p1.data.top_files.Count) hub_files=$($p1.data.hub_files.Count)"
$results += [PSCustomObject]@{ Num=1; Tool="get_workspace_orientation"; Ok=$p1.ok; Data=$p1.data }

# ── 2. prepare_context_pack ──
Write-Host "=== Tool 2: prepare_context_pack ===" -ForegroundColor Cyan
$r2 = Call-McpTool "prepare_context_pack" '{"workspace_id":"brainiak-test","task":"implementar um novo comando CLI para listar memorias por projeto"}'
$p2 = Extract-ToolResult $r2
Write-Host "ok=$($p2.ok) snippets=$($p2.snippets.Count)"
$results += [PSCustomObject]@{ Num=2; Tool="prepare_context_pack"; Ok=$p2.ok; Data=$p2 }

# ── 3. search_workspace ──
Write-Host "=== Tool 3: search_workspace ===" -ForegroundColor Cyan
$r3 = Call-McpTool "search_workspace" '{"workspace_id":"brainiak-test","query":"ToolRegistry","limit":5}'
$p3 = Extract-ToolResult $r3
Write-Host "ok=$($p3.ok) results=$($p3.results.Count)"
$results += [PSCustomObject]@{ Num=3; Tool="search_workspace"; Ok=$p3.ok; Data=$p3 }

# ── 4. find_symbol ──
Write-Host "=== Tool 4: find_symbol ===" -ForegroundColor Cyan
$r4 = Call-McpTool "find_symbol" '{"workspace_id":"brainiak-test","symbol":"ToolRegistry"}'
$p4 = Extract-ToolResult $r4
Write-Host "ok=$($p4.ok) matches=$($p4.matches.Count)"
$results += [PSCustomObject]@{ Num=4; Tool="find_symbol"; Ok=$p4.ok; Data=$p4 }

# ── 5. find_file_by_intent ──
Write-Host "=== Tool 5: find_file_by_intent ===" -ForegroundColor Cyan
$r5 = Call-McpTool "find_file_by_intent" '{"workspace_id":"brainiak-test","intent":"ferramentas MCP de busca de memoria"}'
$p5 = Extract-ToolResult $r5
$filesCount = if ($p5.files) { $p5.files.Count } else { 0 }
$firstFile = if ($p5.files -and $p5.files.Count -gt 0) { $p5.files[0] } else { $null }
Write-Host "ok=$($p5.ok) files=$filesCount first_path=$($firstFile.path) first_score=$($firstFile.score)"
$results += [PSCustomObject]@{ Num=5; Tool="find_file_by_intent"; Ok=$p5.ok; Data=$p5 }

# ── 6. get_related_tests ──
Write-Host "=== Tool 6: get_related_tests ===" -ForegroundColor Cyan
$r6 = Call-McpTool "get_related_tests" '{"workspace_id":"brainiak-test","target":"registry"}'
$p6 = Extract-ToolResult $r6
Write-Host "ok=$($p6.ok) tests=$($p6.tests.Count)"
$results += [PSCustomObject]@{ Num=6; Tool="get_related_tests"; Ok=$p6.ok; Data=$p6 }

# ── 7. find_symbol_references ──
Write-Host "=== Tool 7: find_symbol_references ===" -ForegroundColor Cyan
$r7 = Call-McpTool "find_symbol_references" '{"workspace_id":"brainiak-test","symbol":"ToolRegistry"}'
$p7 = Extract-ToolResult $r7
Write-Host "ok=$($p7.ok) refs=$($p7.refs.Count)"
$results += [PSCustomObject]@{ Num=7; Tool="find_symbol_references"; Ok=$p7.ok; Data=$p7 }

# ── 8. search_workspace_memory ──
Write-Host "=== Tool 8: search_workspace_memory ===" -ForegroundColor Cyan
$r8 = Call-McpTool "search_workspace_memory" '{"workspace_id":"brainiak-test","query":"decisao de arquitetura do sistema de memoria"}'
$p8 = Extract-ToolResult $r8
Write-Host "ok=$($p8.ok) episodes=$($p8.episodes.Count)"
$results += [PSCustomObject]@{ Num=8; Tool="search_workspace_memory"; Ok=$p8.ok; Data=$p8 }

# ── 9. search_global_knowledge ──
Write-Host "=== Tool 9: search_global_knowledge ===" -ForegroundColor Cyan
$r9 = Call-McpTool "search_global_knowledge" '{"query":"padrao de implementacao de tools MCP"}'
$p9 = Extract-ToolResult $r9
Write-Host "ok=$($p9.ok) results=$($p9.results.Count)"
$results += [PSCustomObject]@{ Num=9; Tool="search_global_knowledge"; Ok=$p9.ok; Data=$p9 }

# ── 10. record_memory_event ──
Write-Host "=== Tool 10: record_memory_event ===" -ForegroundColor Cyan
$r10 = Call-McpTool "record_memory_event" '{"content":"Teste de regressao MCP - evento de teste","event_type":"observation","sensitivity":"public"}'
$p10 = Extract-ToolResult $r10
Write-Host "ok=$($p10.ok) event_id=$($p10.event_id)"
$results += [PSCustomObject]@{ Num=10; Tool="record_memory_event"; Ok=$p10.ok; Data=$p10 }

# ── 11. consolidate_memory ──
Write-Host "=== Tool 11: consolidate_memory ===" -ForegroundColor Cyan
$r11 = Call-McpTool "consolidate_memory" '{"dry_run":true,"limit":10}'
$p11 = Extract-ToolResult $r11
Write-Host "ok=$($p11.ok) consolidated=$($p11.consolidated) events_processed=$($p11.events_processed) facts_created=$($p11.facts_created)"
$results += [PSCustomObject]@{ Num=11; Tool="consolidate_memory"; Ok=$p11.ok; Data=$p11 }

# ── 12. outline_module ──
Write-Host "=== Tool 12: outline_module ===" -ForegroundColor Cyan
$r12 = Call-McpTool "outline_module" '{"workspace_id":"brainiak-test","file_path":"crates/brainiak-mcp/src/lib.rs","max_depth":3}'
$p12 = Extract-ToolResult $r12
Write-Host "ok=$($p12.ok) outline_nodes=$($p12.outline_nodes.Count)"
$results += [PSCustomObject]@{ Num=12; Tool="outline_module"; Ok=$p12.ok; Data=$p12 }

# ── 13. replace_ast_node ──
Write-Host "=== Tool 13: replace_ast_node ===" -ForegroundColor Cyan
$testFile = "_mcp_test_replace.rs"
Set-Content -Path "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\$testFile" -Value "fn test_fn() -> u32 { 1 }`n"
$r13 = Call-McpTool "replace_ast_node" "{`"workspace_id`":`"brainiak-test`",`"file_path`":`"$testFile`",`"node_kind`":`"function`",`"node_name`":`"test_fn`",`"replacement`":`"fn test_fn() -> u32 { 42 }`"}"
$p13 = Extract-ToolResult $r13
Write-Host "ok=$($p13.ok) patched=$($p13.patched)"
$results += [PSCustomObject]@{ Num=13; Tool="replace_ast_node"; Ok=$p13.ok; Data=$p13 }
Remove-Item "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\$testFile" -Force -ErrorAction SilentlyContinue

# ── 14. insert_class_method ──
Write-Host "=== Tool 14: insert_class_method ===" -ForegroundColor Cyan
$testFile2 = "_mcp_test_insert.rs"
Set-Content -Path "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\$testFile2" -Value "struct TestStruct`n`nimpl TestStruct {`n    fn existing_method(&self) {}`n}`n"
$r14 = Call-McpTool "insert_class_method" "{`"workspace_id`":`"brainiak-test`",`"file_path`":`"$testFile2`",`"class_name`":`"TestStruct`",`"method_code`":`"    pub fn new_method(&self) -> u32 { 42 }`",`"position`":`"end_of_class`"}"
$p14 = Extract-ToolResult $r14
Write-Host "ok=$($p14.ok) error=$($p14.error)"
$results += [PSCustomObject]@{ Num=14; Tool="insert_class_method"; Ok=$p14.ok; Data=$p14 }
Remove-Item "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\$testFile2" -Force -ErrorAction SilentlyContinue

# ── 15. preview_patch ──
Write-Host "=== Tool 15: preview_patch ===" -ForegroundColor Cyan
$patch = "--- a/_mcp_test_patch.rs`n+++ b/_mcp_test_patch.rs`n@@ -1 +1 @@`n-fn test() -> u32 { 1 }`n+fn test() -> u32 { 42 }`n"
$r15 = Call-McpTool "preview_patch" "{`"workspace_id`":`"brainiak-test`",`"patch`":`"$patch`"}"
$p15 = Extract-ToolResult $r15
Write-Host "ok=$($p15.ok) staging_id=$($p15.staging_id) suggested_health_checks=$($p15.suggested_health_checks)"
$results += [PSCustomObject]@{ Num=15; Tool="preview_patch"; Ok=$p15.ok; Data=$p15 }

# ── 16. read_file ──
Write-Host "=== Tool 16: read_file ===" -ForegroundColor Cyan
$r16 = Call-McpTool "read_file" '{"workspace_id":"brainiak-test","file_path":"build-meta.json","offset":0,"limit":5}'
$p16 = Extract-ToolResult $r16
Write-Host "ok=$($p16.ok) lines_read=$($p16.lines_read) total_lines=$($p16.total_lines)"
$results += [PSCustomObject]@{ Num=16; Tool="read_file"; Ok=$p16.ok; Data=$p16 }

# ── 17. write_file ──
Write-Host "=== Tool 17: write_file ===" -ForegroundColor Cyan
$r17 = Call-McpTool "write_file" '{\"workspace_id\":\"brainiak-test\",\"file_path\":\"_mcp_test_write.md\",\"content\":\"# Teste`nescrevendo conteudo de teste\",\"create_if_missing\":true}'
# write_file needs raw JSON - use raw string
$body17 = '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"write_file","arguments":{"workspace_id":"brainiak-test","file_path":"_mcp_test_write.md","content":"# Teste\nescrevendo conteudo de teste","create_if_missing":true}}}'
try {
    $r17 = Invoke-RestMethod -Uri $baseUrl -Method POST -Headers $headers -Body $body17 -TimeoutSec 30
    $p17 = Extract-ToolResult $r17
} catch { $p17 = @{ ok = $false; error = $_.Exception.Message } }
Write-Host "ok=$($p17.ok) written=$($p17.written) bytes_written=$($p17.bytes_written)"
$results += [PSCustomObject]@{ Num=17; Tool="write_file"; Ok=$p17.ok; Data=$p17 }
Remove-Item "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\_mcp_test_write.md" -Force -ErrorAction SilentlyContinue

# ── 18. apply_patch ──
Write-Host "=== Tool 18: apply_patch ===" -ForegroundColor Cyan
# Create test file, preview patch, run health checks, apply patch
Set-Content -Path "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\_mcp_test_apply.rs" -Value "fn test() -> u32 { 1 }`n"
$patch18 = "--- a/_mcp_test_apply.rs`n+++ b/_mcp_test_apply.rs`n@@ -1 +1 @@`n-fn test() -> u32 { 1 }`n+fn test() -> u32 { 42 }`n"
# Step 1: preview
$body18a = "{`"jsonrpc`":`"2.0`",`"id`":1,`"method`":`"tools/call`",`"params`":{`"name`":`"preview_patch`",`"arguments`":{`"workspace_id`":`"brainiak-test`",`"patch`":`"$patch18`"}}}"
try {
    $r18a = Invoke-RestMethod -Uri $baseUrl -Method POST -Headers $headers -Body $body18a -TimeoutSec 30
    $p18a = Extract-ToolResult $r18a
    $stagingId = $p18a.staging_id
    Write-Host "  preview: ok=$($p18a.ok) staging_id=$stagingId"
    # Step 2: health check
    $body18b = "{`"jsonrpc`":`"2.0`",`"id`":1,`"method`":`"tools/call`",`"params`":{`"name`":`"run_health_checks`",`"arguments`":{`"workspace_id`":`"brainiak-test`",`"task_id`":`"test-apply-001`",`"staging_id`":`"$stagingId`"}}}"
    $r18b = Invoke-RestMethod -Uri $baseUrl -Method POST -Headers $headers -Body $body18b -TimeoutSec 120
    $p18b = Extract-ToolResult $r18b
    $healthToken = $p18b.health_token
    Write-Host "  health: ok=$($p18b.ok) all_pass=$($p18b.all_pass) health_token=$healthToken"
    # Step 3: apply
    $body18c = "{`"jsonrpc`":`"2.0`",`"id`":1,`"method`":`"tools/call`",`"params`":{`"name`":`"apply_patch`",`"arguments`":{`"workspace_id`":`"brainiak-test`",`"file_path`":`"_mcp_test_apply.rs`",`"patch`":`"$patch18`",`"staging_id`":`"$stagingId`",`"health_token`":`"$healthToken`"}}}"
    $r18c = Invoke-RestMethod -Uri $baseUrl -Method POST -Headers $headers -Body $body18c -TimeoutSec 30
    $p18c = Extract-ToolResult $r18c
    Write-Host "  apply: ok=$($p18c.ok) applied=$($p18c.applied) promoted=$($p18c.promoted)"
    $results += [PSCustomObject]@{ Num=18; Tool="apply_patch"; Ok=$p18c.ok; Data=$p18c }
} catch {
    Write-Host "  apply failed: $_"
    $results += [PSCustomObject]@{ Num=18; Tool="apply_patch"; Ok=$false; Data=@{ error=$_.Exception.Message } }
}
Remove-Item "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\_mcp_test_apply.rs" -Force -ErrorAction SilentlyContinue

# ── 19. run_health_checks ──
Write-Host "=== Tool 19: run_health_checks ===" -ForegroundColor Cyan
$r19 = Call-McpTool "run_health_checks" '{"workspace_id":"brainiak-test","task_id":"test-health-001","cwd":"."}' 120
$p19 = Extract-ToolResult $r19
Write-Host "ok=$($p19.ok) all_pass=$($p19.all_pass) health_token=$($p19.health_token)"
$results += [PSCustomObject]@{ Num=19; Tool="run_health_checks"; Ok=$p19.ok; Data=$p19 }

# ── 20. parse_compiler_output ──
Write-Host "=== Tool 20: parse_compiler_output ===" -ForegroundColor Cyan
$compilerOutput = "error[E0599]: no method named `nonexistent` found for struct `Foo` in the current model`n  --> src/main.rs:10:5`n   |`n10 |     foo.nonexistent();`n   |     ^^^^^^^^^^^^^^^^ method not found"
$body20 = "{`"jsonrpc`":`"2.0`",`"id`":1,`"method`":`"tools/call`",`"params`":{`"name`":`"parse_compiler_output`",`"arguments`":{`"workspace_id`":`"brainiak-test`",`"output`":`"error[E0599]: no method named 'nonexistent' found for struct 'Foo' in the current model`n  --> src/main.rs:10:5`n   |`n10 |     foo.nonexistent();`n   |     ^^^^^^^^^^^^^^^^ method not found`"`"}}}"
try {
    $r20 = Invoke-RestMethod -Uri $baseUrl -Method POST -Headers $headers -Body $body20 -TimeoutSec 30
    $p20 = Extract-ToolResult $r20
} catch { $p20 = @{ ok = $false; error = $_.Exception.Message } }
Write-Host "ok=$($p20.ok) diagnostics=$($p20.diagnostics.Count)"
$results += [PSCustomObject]@{ Num=20; Tool="parse_compiler_output"; Ok=$p20.ok; Data=$p20 }

# ── 21. terminal_run ──
Write-Host "=== Tool 21: terminal_run ===" -ForegroundColor Cyan
$r21 = Call-McpTool "terminal_run" '{"command":"echo hello world"}'
$p21 = Extract-ToolResult $r21
Write-Host "ok=$($p21.ok) exit_code=$($p21.exit_code) error=$($p21.error)"
$results += [PSCustomObject]@{ Num=21; Tool="terminal_run"; Ok=$p21.ok; Data=$p21 }

# ── 22. terminal_output ──
Write-Host "=== Tool 22: terminal_output ===" -ForegroundColor Cyan
$r22 = Call-McpTool "terminal_output" '{"session_id":"nonexistent"}'
$p22 = Extract-ToolResult $r22
Write-Host "ok=$($p22.ok) error=$($p22.error)"
$results += [PSCustomObject]@{ Num=22; Tool="terminal_output"; Ok=$p22.ok; Data=$p22 }

# ── 23. terminal_list ──
Write-Host "=== Tool 23: terminal_list ===" -ForegroundColor Cyan
$r23 = Call-McpTool "terminal_list" '{}'
$p23 = Extract-ToolResult $r23
Write-Host "ok=$($p23.ok) sessions=$($p23.sessions.Count) error=$($p23.error)"
$results += [PSCustomObject]@{ Num=23; Tool="terminal_list"; Ok=$p23.ok; Data=$p23 }

# ── 24. terminal_stop ──
Write-Host "=== Tool 24: terminal_stop ===" -ForegroundColor Cyan
$r24 = Call-McpTool "terminal_stop" '{"session_id":"nonexistent"}'
$p24 = Extract-ToolResult $r24
Write-Host "ok=$($p24.ok) error=$($p24.error)"
$results += [PSCustomObject]@{ Num=24; Tool="terminal_stop"; Ok=$p24.ok; Data=$p24 }

# ── 25. list_subagents ──
Write-Host "=== Tool 25: list_subagents ===" -ForegroundColor Cyan
$r25 = Call-McpTool "list_subagents" '{"workspace_id":"brainiak-test"}'
$p25 = Extract-ToolResult $r25
Write-Host "ok=$($p25.ok) subagents=$($p25.subagents.Count)"
$results += [PSCustomObject]@{ Num=25; Tool="list_subagents"; Ok=$p25.ok; Data=$p25 }

# ── 26. search_event_memory ──
Write-Host "=== Tool 26: search_event_memory ===" -ForegroundColor Cyan
$r26 = Call-McpTool "search_event_memory" '{"workspace_id":"brainiak-test"}'
$p26 = Extract-ToolResult $r26
Write-Host "ok=$($p26.ok) events=$($p26.events.Count)"
$results += [PSCustomObject]@{ Num=26; Tool="search_event_memory"; Ok=$p26.ok; Data=$p26 }

# ── 27. upsert_memory_event ──
Write-Host "=== Tool 27: upsert_memory_event ===" -ForegroundColor Cyan
$r27 = Call-McpTool "upsert_memory_event" '{"workspace_id":"brainiak-test","content":"Evento de teste interno - regressao"}'
$p27 = Extract-ToolResult $r27
Write-Host "ok=$($p27.ok) event_id=$($p27.event_id) upserted=$($p27.upserted)"
$results += [PSCustomObject]@{ Num=27; Tool="upsert_memory_event"; Ok=$p27.ok; Data=$p27 }

# ── 28. run_doctor ──
Write-Host "=== Tool 28: run_doctor ===" -ForegroundColor Cyan
$r28 = Call-McpTool "run_doctor" '{}'
$p28 = Extract-ToolResult $r28
Write-Host "ok=$($p28.ok) status=$($p28.status) checks=$($p28.checks.Count)"
$results += [PSCustomObject]@{ Num=28; Tool="run_doctor"; Ok=$p28.ok; Data=$p28 }

# ── 29. search_audit_log ──
Write-Host "=== Tool 29: search_audit_log ===" -ForegroundColor Cyan
$r29 = Call-McpTool "search_audit_log" '{}'
$p29 = Extract-ToolResult $r29
Write-Host "ok=$($p29.ok) events=$($p29.events.Count)"
$results += [PSCustomObject]@{ Num=29; Tool="search_audit_log"; Ok=$p29.ok; Data=$p29 }

# ── 30. configure_subagent ──
Write-Host "=== Tool 30: configure_subagent ===" -ForegroundColor Cyan
$r30 = Call-McpTool "configure_subagent" '{"workspace_id":"brainiak-test","profile_id":"test-profile-regression"}'
$p30 = Extract-ToolResult $r30
Write-Host "ok=$($p30.ok) configured=$($p30.configured) installed=$($p30.installed)"
$results += [PSCustomObject]@{ Num=30; Tool="configure_subagent"; Ok=$p30.ok; Data=$p30 }

# ── 31. run_backup ──
Write-Host "=== Tool 31: run_backup ===" -ForegroundColor Cyan
$r31 = Call-McpTool "run_backup" '{"workspace_id":"brainiak-test"}'
$p31 = Extract-ToolResult $r31
Write-Host "ok=$($p31.ok) backup_id=$($p31.backup_id) bytes=$($p31.bytes)"
$results += [PSCustomObject]@{ Num=31; Tool="run_backup"; Ok=$p31.ok; Data=$p31 }

# ── 32. list_backups ──
Write-Host "=== Tool 32: list_backups ===" -ForegroundColor Cyan
$r32 = Call-McpTool "list_backups" '{"workspace_id":"brainiak-test"}'
$p32 = Extract-ToolResult $r32
Write-Host "ok=$($p32.ok) backups=$($p32.backups.Count)"
$results += [PSCustomObject]@{ Num=32; Tool="list_backups"; Ok=$p32.ok; Data=$p32 }

# ── 33. git_status ──
Write-Host "=== Tool 33: git_status ===" -ForegroundColor Cyan
$r33 = Call-McpTool "git_status" '{}'
$p33 = Extract-ToolResult $r33
Write-Host "ok=$($p33.ok) branch=$($p33.branch) is_dirty=$($p33.is_dirty)"
$results += [PSCustomObject]@{ Num=33; Tool="git_status"; Ok=$p33.ok; Data=$p33 }

# ── 34. search_conversations ──
Write-Host "=== Tool 34: search_conversations ===" -ForegroundColor Cyan
$r34 = Call-McpTool "search_conversations" '{"workspace_id":"brainiak-test","query":"ToolRegistry"}'
$p34 = Extract-ToolResult $r34
Write-Host "ok=$($p34.ok) results=$($p34.results.Count)"
$results += [PSCustomObject]@{ Num=34; Tool="search_conversations"; Ok=$p34.ok; Data=$p34 }

# ── Summary ──
Write-Host "`n=== SUMMARY ===" -ForegroundColor Yellow
$pass = ($results | Where-Object { $_.Ok -eq $true }).Count
$fail = ($results | Where-Object { $_.Ok -ne $true }).Count
Write-Host "PASS: $pass / 34"
Write-Host "FAIL: $fail / 34"
$results | ForEach-Object { Write-Host "  $($_.Num). $($_.Tool): $(if ($_.Ok) { 'PASS' } else { 'FAIL' })" }

# Save results to JSON
$results | ConvertTo-Json -Depth 5 | Out-File "c:\Users\mafsc\Documents\Projects\Brainiak_Memory_System\audits\mcp-test-results-v2.json"
Write-Host "`nResults saved to audits/mcp-test-results-v2.json"
