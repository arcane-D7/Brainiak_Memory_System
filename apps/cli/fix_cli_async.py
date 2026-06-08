import re
import sys

FILE = r"apps\cli\src\main.rs"

with open(FILE, "r", encoding="utf-8") as f:
    text = f.read()

# Replace patterns where handle_tool(...) is followed by ? and used as a result
# We need to wrap the handle_tool call with block_on
# Pattern: let something = handle_tool(&request|&req, &index)?;
# Must be careful not to replace multiple times inside the same line.

def replacer(match):
    prefix = match.group(1)
    call = match.group(2)  # e.g. "handle_tool(&request, &index)"
    suffix = match.group(3)  # e.g. "?;"
    # For smoke-test inside check! macro, the assignment is:
    # "let response = handle_tool(&request, &index)?;"
    # We change to:
    # "let response = tokio::runtime::Runtime::new().unwrap().block_on(handle_tool(&request, &index))?;"
    return f'{prefix}tokio::runtime::Runtime::new().unwrap().block_on({call}){suffix}'

# Use regex: capture "let\s+\w+\s*=\s*" before and "\?\s*;" or "\?\s*\}" after
# But handle_tool is called inside a closure `|| -> Result<...>` so it uses `?` operator.
# We'll be more specific and just replace `handle_tool(&request, &index)?` and `handle_tool(&req, &index)?` everywhere.

# Replace all occurrences of `handle_tool(&request, &index)?` with block_on
for pattern in [
    "handle_tool(&request, &index)?",
    "handle_tool(&req, &index)?",
]:
    text = text.replace(
        pattern,
        f"tokio::runtime::Runtime::new().unwrap().block_on({pattern.rstrip('?')})?",
    )

with open(FILE, "w", encoding="utf-8") as f:
    f.write(text)

print("Replaced handle_tool calls in CLI with block_on wrappers.")
