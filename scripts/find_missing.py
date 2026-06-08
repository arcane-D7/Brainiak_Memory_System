with open('crates/brainiak-mcp/src/lib.rs', 'r', encoding='utf-8') as f:
    for i, line in enumerate(f, 1):
        if 'anyhow!("missing' in line:
            print(f'{i}: {line.rstrip()}')
        elif 'ok_or_else(|| anyhow!' in line:
            print(f'{i}: {line.rstrip()}')
