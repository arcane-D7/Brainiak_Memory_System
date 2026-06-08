import os

INFILE = 'crates/brainiak-mcp/src/lib.rs'

with open(INFILE, 'r', encoding='utf-8') as f:
    lines = f.readlines()

# Find the line with "fn find_symbol_missing_arg_returns_error"
found = False
for i, line in enumerate(lines, 1):
    if 'fn find_symbol_missing_arg_returns_error()' in line:
        print(f"Found test at line {i}")
        # lines is 0-indexed. i is the 1-based line number.
        # `fn` line is at lines[i-1]. Next lines:
        # line i   (0-based index i-1): blank or # maybe blank?
        # line i+1 (0-based index i):   let r = req(...)
        # line i+2 (0-based index i+1): assert!(...)
        # So assert! is at lines[i+1]
        if 'assert!(handle_tool(&r, &empty_index()).is_err());' in lines[i+1]:
            lines[i+1] = '''        let resp = handle_tool(&r, &empty_index()).unwrap();
        assert!(!resp.ok);
        assert_eq!(resp.output["error"], "missing_param");
'''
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
