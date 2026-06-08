import re

INFILE = 'crates/brainiak-mcp/src/lib.rs'

def read_file_lines(path):
    with open(path, 'r', encoding='utf-8') as f:
        return f.readlines()

def write_file_lines(path, lines):
    with open(path, 'w', encoding='utf-8') as f:
        f.writelines(lines)

lines = read_file_lines(INFILE)

# Find all target blocks (ok_or_else with "missing" messages)
targets = []
for i, line in enumerate(lines):
    if '.ok_or_else(|| anyhow!("missing' in line:
        targets.append(i)

# For each target, find the start of the let statement by looking backward.
all_ok = True
replacement_info = []
for ok_idx in targets:
    # Determine the let-start index by looking backward for a line that starts with 'let ' after indentation.
    let_start = None
    for j in range(ok_idx, -1, -1):
        stripped = lines[j].lstrip()
        if stripped.startswith('let '):
            # Make sure this is the let for our ok_or_else chain, not some other let.
            # The let should have `.args.get` or `.get("` somewhere after it (or `params.and_then`).
            # Let's just accept the first `let` we encounter going backward.
            # But be careful: we might hit a previous `let` that belongs to a different statement.
            # A decent check: the line must have a chain call like `.get(`.
            if '.get(' in lines[j] or j+1 < len(lines) and '.get(' in lines[j+1]:
                let_start = j
                break
    if let_start is None:
        print(f"ERROR: Could not find let-start for ok_or_else at line {ok_idx+1}")
        all_ok = False
        continue
    
    old_block = lines[let_start:ok_idx+1]
    
    # Extract parameter name from the ok_or_else line.
    # The last part will contain the message like "missing symbol")?;
    msg_line = lines[ok_idx].strip()
    match = re.search(r'anyhow!\("missing ([^\"]+)"\)', msg_line)
    if not match:
        print(f"ERROR: Could not extract param from: {msg_line}")
        all_ok = False
        continue
    param = match.group(1)
    
    # Determine indentation from the let line.
    indent = lines[let_start][:len(lines[let_start]) - len(lines[let_start].lstrip())]
    subindent = indent
    # The `let` line might be like `            let content = request.args.get("content")`
    # But we also need to extract the chain.
    
    # Build the match expression by scanning from let_start to ok_idx for the chain.
    # The actual expression is the content from `let param = ` through `ok_or_else...`.
    # Let's reconstruct by joining the let line (without `let param = `) and all subsequent lines up to but not including the ok_or_else line.
    let_line = lines[let_start]
    # Remove leading indent and "let param ="
    let_prefix = re.match(r'(\s*let\s+\w+\s+=\s+)', let_line)
    if not let_prefix:
        print(f"ERROR: Could not parse let line: {let_line.rstrip()}")
        all_ok = False
        continue
    prefix_len = len(let_prefix.group(0))
    match_expr = let_line[prefix_len:].rstrip('\n').rstrip()
    # Append the chain lines (without indent). Keep parenthesization.
    # For multi-line, the other lines are typically 4 spaces more indented.
    # But we want to preserve the expression by stripping just the extra sub-indent, 
    # and joining with spaces (if needed). Since Rust allows line breaks with just
    # indentation, we can join with nothing (i.e., "...\n    ...")
    # Actually the simplest is to keep the lines and just wrap with `match`/`{`/`}`.
    
    # But we need to build a new block with the SAME expression.
    # Easier: reindent the old block's content lines into a `match` block.
    inner_lines = []
    for line in lines[let_start+1:ok_idx]:
        inner_lines.append(line.rstrip('\n'))
    
    # The match expression is the first line without `let ... = ` plus the chain lines.
    expr_first = let_line[prefix_len:].rstrip('\n').rstrip()
    if inner_lines:
        # The old lines have extra indentation. We need to dedent them relative to the `let` indent.
        # Actually it's easier to just use `match expr_first {` on one line if short enough.
        # But for multi-line expressions (like `request\n    .args`), we need to preserve them.
        # Let's build a composite: the first line followed by the rest, but dedented to match `let` indent.
        # The `match` keyword goes at `let` indent, `Some(s) => s,` at `let` indent + `    `.
        # Actually, for simplicity, we can use a single-line match if the expression is just request.args.get(...).
        # But for multi-line expressions like params chains, we want to keep them multi-line.
        
        # Let's use a simpler approach: combine everything into one `match` block.
        # The match expression: expr_first + ' ' + each chain line trimmed and space-separated.
        # But that might lose the formatting.
        # Alternative: keep the expression as multi-line, but indent it correctly inside `match`.
        # `match` starts at indent level, expression continues at indent+4.
        # `Some(s) => s,` at indent+4, `None => ...` at indent+4, `}` at indent.
        
        # For simplicity and safety, let's extract the expression into a variable first.
        # We can use a temporary expression assignment without multi-line formatting issues.
        # But this is getting complex.
        
        # Actually, `match old_block { Some(s) => s, None => return ... }` works even on multi-line.
        # We just need to indent correctly:
        #   let x = match expr {
        #       Some(s) => s,
        #       None => return ...,
        #   };
        # where `expr` is on the same line as `match`.
        # For multi-line expressions `request\n    .args...` we can just put them inline, or we can wrap them in parens.
        # Example: 
        #   let x = match (request
        #       .args
        #       .get("x")
        #       .and_then(|v| v.as_str())) {
        # But that's ugly and may not compile.
        
        #Simpler: use the exact old expression spanning multiple lines, but reindent under `match`.
        #   let x = match (  <-- note new indent
        #       request  <-- same relative indent
        #           .args
        #           .get("x")
        #           .and_then(|v| v.as_str())
        #       ) {      <-- close parens
        #       Some(s) => s,
        #       None => return ...,
        #   };
        # But that changes semantics.
        
        # The cleanest way: keep the multi-line expression as-is after `match `, then use `{` at the end of the `.and_then` line.
        # Wait, chain methods in Rust can be broken across lines. So:
        #   let x = match request
        #       .args
        #       .get("x")
        #       .and_then(|v| v.as_str()) {
        #       Some(s) => s,
        #       None => return ...,
        #   };
        # But Rust might expect `{` on the same line? Actually `match expr {` is correct; `expr` can span multiple lines.
        # The issue is that in Rust, you can write:
        #   match request
        #       .args
        #       .get("x")
        #       .and_then(|v| v.as_str()) {
        #       Some(s) => s,
        #       None => ...,
        #   }
        # This is valid.
        # So we'll output:
        # `indent` + 'let ' + param + ' = match ' + expr_first + '\n'
        # then chain lines at their original indentation (which is indent + 4 more?)
        # then `indent` + '    {\n' -- no wait, `{` goes after the last chain line.
        # Actually, in the original block, the `.ok_or_else` is the LAST line. 
        # Before that are the chain lines.
        # We'll replace the `.ok_or_else` line with `Some(s) => s,` and `None => return ...`.
        # So the new block looks like:
        #   indent + 'let ' + param + ' = match ' + expr_first + '\n'
        #   inner_lines (unchanged)\n'
        #   indent + '    {'  -- no, the `{` should go on the `and_then` line or a new line matching indentation.
        # Actually, the best is to put `{` on its own line after the chain, at the same indent.
        # NO! In Rust, for multi-line expressions, the `{` after `match` must be on the same line as the last expression token or on a new line before the match arms.
        # Example:
        #   match request
        #       .args
        #       .get("x") {
        #       Some(s) => s,
        # ...
        # The `{` can be on a new line or at the end.
        # The safest is to put `{` on the line after the expression, at the same indentation as `let`.
        #   let x = match request
        #       .args
        #       .get("x")
        #       .and_then(|v| v.as_str()) {
        #       Some(s) => s,
        #       None => return ...,
        #   };
        # Wait, is `{` after `.and_then(...)` valid when on its own line? Yes.
        
        pass
    
    # For rays of simplicity, let's take a different approach entirely:
    # Since I only need to standardize error responses, I can keep the original `.ok_or_else` but replace it 
    # with one that returns a structured Error type, and then in the caller I check for that.
    # But that would require restructuring callers too.
    
    # An even simpler approach: replace every `let x = request... .ok_or_else(|| anyhow!("missing x"))?;`
    # with `let x = request... .ok_or_else(|| anyhow!("missing x")).map_err(|e| e)?;` -- no change in behavior.
    # That doesn't standardize anything.
    
    # OK, I think the SIMPLEST robust transformation is:
    # Instead of trying to replace 5-line blocks, replace only the `.ok_or_else(|| anyhow!(...));` line
    # with a helper that returns the structured response directly. Then wrap it so that it works with `?`.
    # We can do:
    #   .ok_or_else(|| anyhow!("missing x"))
    #   .and_then(|val| Ok(val))
    #   .map_err(|_| missing_param_response(...).unwrap_err())?
    # No that's still ugly.
    
    # Actually, I have a MUCH simpler idea. Don't restructure the let statements at all.
    # Just replace the `.ok_or_else(|| anyhow!("missing X"))?` with a call to a new function that 
    # returns an EMPTY tool response but the `?` will propagate it as an error... no.
    
    # Wait, what if I change the return type of handle_tool to NOT use `anyhow::Error`, but a custom 
    # error enum that can carry structured JSON? Then `.ok_or_else(|| anyhow!("missing x"))?.into_error()`? 
    # No, this would be a massive refactor.
    
    # Let me reconsider the user's request: "standardize error returns to {error, message, hint} JSON".
    # The simplest way is to make `handle_tool` always return `Ok(ToolResponse)`, where `ToolResponse { ok: false, output: ... }` 
    # is used for errors. This is what I was trying to do. But it broke the test.
    
    # Since we're changing the behavior of `handle_tool` (returning Ok with ok=false instead of Err), 
    # we MUST update the tests and the callers to handle this. The callers in `handle_jsonrpc_message` 
    # probably just unwrap or check `is_ok()`. Let me look at how `handle_tool` is called.

print("Error: current approach is too complex. Will simplify by using string-only replacements.")
