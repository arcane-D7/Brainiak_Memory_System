# Desktop Guide

Brainiak Desktop is a Tauri v2 application in `apps/desktop`. It packages the React dashboard and embeds the Brainiak REST API.

## Runtime behavior

- Product name: `Brainiak`.
- Bundle identifier: `ai.brainiak.desktop`.
- API address: `127.0.0.1:7747`.
- Default window: `1280x800`; minimum `900x600`.
- A single-instance PID lock is stored in the system temporary directory and stale locks are recovered.
- Closing the window hides the app to the system tray; quitting from the tray exits the process.
- The embedded API continues running while the window is hidden.
- The Tauri command `get_api_key` supplies the API key to the dashboard without manual copy/paste.

The authoritative settings are in `apps/desktop/src-tauri/tauri.conf.json` and `apps/desktop/src-tauri/src/lib.rs`.

## Build and run

```bash
cd apps/desktop
npm install
npm run dev
npm run build
```

The Tauri configuration builds the dashboard from `../../dashboard/dist` using `scripts/pre-tauri-build.ps1`. On Windows, the installer uses the repository NSIS template and current-user install mode. (S105-001: Windows is one *sibling* release platform — the three-OS installer matrix, where MSIX/NSIS is just the Windows variant, is normative in [`docs/signing-readiness.md` §4](signing-readiness.md#4-release-engineering--platform-matrix-s105-001).)

## API and storage

Desktop and CLI share `~/.brainiak/auth.db`. The embedded server binds to loopback only. Use the dashboard for normal operation or call the API directly with the Bearer key from the local database/CLI:

```bash
brainiak api-key
curl -H "Authorization: Bearer <key>" http://127.0.0.1:7747/api/v1/workspaces
```

Do not expose port `7747` to an untrusted network.

## Troubleshooting

- Another instance message: close the existing Brainiak process or remove only a stale `brainiak-desktop.lock` from the system temp directory after confirming the process is gone.
- API not ready: check whether port `7747` is already occupied.
- Blank dashboard: rebuild the frontend and desktop package so `dashboard/dist` exists.
- Windows rendering/build issues: install WebView2 and the Tauri Rust prerequisites.
