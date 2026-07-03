#!/usr/bin/env bash
set -euo pipefail

# === Brainiak Terminal Installer ===
# Builds the brainiak-terminal binary in release mode, copies it to
# ~/.brainiak/bin/, and adds that directory to PATH.

FORCE=false
if [[ "$#" -gt 0 && "$1" == "--force" ]]; then
    FORCE=true
fi

echo "=== Brainiak Terminal Installer ==="

# Step 1: Build the binary in release mode
echo "[1/4] Building brainiak-terminal (release)..."
cargo build -p brainiak-terminal --release

# Step 2: Determine source and destination paths
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SOURCE="$SCRIPT_DIR/../target/release/brainiak-terminal"
DEST_DIR="$HOME/.brainiak/bin"
DEST="$DEST_DIR/brainiak-terminal"

# Step 3: Create destination directory
echo "[2/4] Creating destination directory: $DEST_DIR"
mkdir -p "$DEST_DIR"

# Step 4: Copy binary
echo "[3/4] Installing binary..."
if [[ -f "$DEST" && "$FORCE" == false ]]; then
    read -p "brainiak-terminal already exists. Overwrite? (y/N) " response
    if [[ "$response" != "y" && "$response" != "Y" ]]; then
        echo "Installation cancelled."
        exit 0
    fi
fi
cp "$SOURCE" "$DEST"
chmod +x "$DEST"
echo "  Installed to: $DEST"

# Step 5: Update PATH (add to shell config)
echo "[4/4] Updating PATH..."

# Determine which shell config file to use
SHELL_NAME="$(basename "$SHELL")"
if [[ "$SHELL_NAME" == "zsh" ]]; then
    CONFIG_FILE="$HOME/.zshrc"
elif [[ "$SHELL_NAME" == "bash" ]]; then
    CONFIG_FILE="$HOME/.bashrc"
else
    CONFIG_FILE="$HOME/.profile"
fi

# Check if DEST_DIR is already in PATH
if [[ ":$PATH:" != *":$DEST_DIR:"* ]]; then
    # Add to shell config
    if ! grep -q "$DEST_DIR" "$CONFIG_FILE" 2>/dev/null; then
        echo "" >> "$CONFIG_FILE"
        echo "# Brainiak terminal binary" >> "$CONFIG_FILE"
        echo "export PATH=\"\$PATH:$DEST_DIR\"" >> "$CONFIG_FILE"
        echo "  Added $DEST_DIR to $CONFIG_FILE"
    else
        echo "  $DEST_DIR already in $CONFIG_FILE"
    fi
    # Also add to current session
    export PATH="$PATH:$DEST_DIR"
else
    echo "  $DEST_DIR is already in PATH"
fi

# Step 6: Verify
echo ""
echo "=== Installation Complete ==="
echo "Verifying installation..."
if "$DEST" --version; then
    echo ""
    echo "✓ brainiak-terminal installed successfully!"
    echo "  Run 'brainiak-terminal --help' to get started."
    echo "  Note: Restart your terminal or run 'source $CONFIG_FILE' for PATH changes."
else
    echo "Warning: Binary installed but --version check failed." >&2
fi