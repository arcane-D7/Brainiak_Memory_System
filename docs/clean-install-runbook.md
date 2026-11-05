# Clean-Install Runbook — S75-004

This runbook covers the two validated clean-install paths for Brainiak packaging
validation (S75-004, re-scoped multi-platform per S105-001).

## Prerequisites

- Host: Windows 11 Pro with `Containers-DisposableClientVM` feature enabled.
- WSL2: Ubuntu-24.04 installed (`wsl -d Ubuntu-24.04`, default user `brainiak`,
  sudo NOPASSWD, systemd on).
- Repo cloned at `C:\Users\mafsc\Documents\Projects\Brainiak_Memory_System`.
- Rust toolchain available on both host (for Windows artifact prep) and WSL
  (for Linux build).

---

## Variant A — Windows Sandbox (post-reboot)

> ⚠️ **Windows Sandbox requires a reboot after enabling
> `Containers-DisposableClientVM`.** The `.wsb` file and runner script are ready;
> launch them only after the host has been restarted and `WindowsSandbox.exe`
> is present.

### Steps

1. **Prepare artifacts on the host** (before launching sandbox):
   ```powershell
   cd C:\Users\mafsc\Documents\Projects\Brainiak_Memory_System
   # Build or copy the installer artifact into dist/
   mkdir -p dist
   # Example: copy NSIS installer + install.ps1
   Copy-Item target\release\brainiak-desktop-setup.exe dist\
   Copy-Item scripts\install.ps1 dist\scripts\clean-install\
   ```

2. **Ensure output directory exists**:
   ```powershell
   New-Item -ItemType Directory -Force clean-install-output
   ```

3. **Launch Windows Sandbox**:
   - Double-click `scripts\clean-install\windows-sandbox.wsb`, or:
     ```powershell
     WindowsSandbox.exe scripts\clean-install\windows-sandbox.wsb
     ```
   - The sandbox auto-runs `run-clean-install-windows.ps1` via `<LogonCommand>`.

4. **Collect results**:
   - Structured log: `clean-install-output\clean-install-windows.log.jsonl`
   - Summary: `clean-install-output\clean-install-windows-summary.json`
   - Both are written to the writable mapped folder and persist after sandbox
     shutdown.

5. **Verify PASS**: check that `summary.result == "PASS"` and all stages are OK.

### Re-running

Each sandbox launch is a fresh VM. Simply close the sandbox window and
re-launch the `.wsb` file. No manual cleanup needed.

---

## Variant B — Linux / WSL2

### First run (or re-run on existing distro)

```bash
# From Windows host:
wsl -d Ubuntu-24.04 -- bash -c 'cd /mnt/c/Users/mafsc/Documents/Projects/Brainiak_Memory_System && chmod +x scripts/clean-install/run-clean-install-linux.sh && ./scripts/clean-install/run-clean-install-linux.sh'
```

Or from inside WSL:
```bash
cd /mnt/c/Users/mafsc/Documents/Projects/Brainiak_Memory_System
chmod +x scripts/clean-install/run-clean-install-linux.sh
./scripts/clean-install/run-clean-install-linux.sh
```

Results land in `clean-install-output/` (repo root):
- `clean-install-linux.log.jsonl` — structured per-stage log
- `clean-install-linux-summary.json` — final PASS/FAIL summary
- `build.log` — full cargo build output

### Resetting to a truly clean machine

To simulate a brand-new Linux install without reinstalling Ubuntu:

```powershell
# From Windows host (destructive — unregisters the distro):
wsl --unregister Ubuntu-24.04
# Then reinstall from Microsoft Store or:
wsl --install Ubuntu-24.04
```

After reinstall, ensure the default user is `brainiak` with sudo NOPASSWD:
```bash
# Inside WSL as root (wsl -d Ubuntu-24.04 -u root):
useradd -m -s /bin/bash brainiak
echo 'brainiak ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/brainiak
```

### Build profile override

The script defaults to the `core` profile (lightest, from S100-001). To test
a different composition:

```bash
BRAINIAK_BUILD_PROFILE=memory ./scripts/clean-install/run-clean-install-linux.sh
```

Valid profiles: `core`, `memory`, `mcp`, `gateway`, `full`.

---

## Evidence retention

All logs and summaries are gitignored by convention (output artifacts). Commit
only the harness scripts and this runbook. Reference log excerpts in sprint
tickets as inline evidence.