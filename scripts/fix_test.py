import os

INFILE = 'crates/brainiak-mcp/src/lib.rs'

with open(INFILE, 'r', encoding='utf-8') as f:
    lines = f.readlines()

# Find the line with "fn find_symbol_missing_arg_returns_error"
found = False
for i, line in enumerate(lines, 1):
    if 'fn find_symbol_missing_arg_returns_error()' in line:
        print(f"Found test at line {i}")
        # lines is 0-indexed; current line is lines[i-1].
        # We want lines[i] (1-based) = the `assert!` line which is at 0-based index i+1-1 = i?
        # Actually: line i is lines[i-1], line i+1 is lines[i], etc.
        if 'assert!(handle_tool(&r, &empty_index()).is_err());' in lines[i]:
            lines[i] = '''        let resp = handle_tool(&r, &empty_index()).unwrap();
        assert!(!resp.ok);
        assert_eq!(resp.output["error"], "missing_param");
'''
            #   i   : let r = req(...)
            #   i+1 : assert!(handle_tool...)
            # After replacement:
            #   i   : let r = req(...)
            #   i+1 : let resp = handle_tool...unwrap();
            #   i+2 : assert!(!resp.ok);
            #   i+3 : assert_eq!...
            # This matches desired output.
            found = True
            break
        else:
            print(f"Line {i+2} = {lines[i+1].rstrip()}")
            print("ERROR: pattern mismatch")

if not found:
    print("ERROR: Could not find and replace test")
else:
    print("OK: Updated test")
    with open(INFILE, 'w', encoding='utf-8') as f:
        f.writelines(lines)
    print("Written")
