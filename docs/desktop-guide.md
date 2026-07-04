# Brainiak Desktop Guide

> A comprehensive guide to the Brainiak Tauri v2 desktop application.

## Table of Contents

1. [Overview](#overview)
2. [Installation](#installation)
   - [System Requirements](#system-requirements)
   - [Windows](#windows)
   - [Linux](#linux)
   - [macOS](#macos)
3. [First Run](#first-run)
   - [Initial Launch](#initial-launch)
   - [Workspace Configuration](#workspace-configuration)
   - [Connecting to the API](#connecting-to-the-api)
4. [System Tray](#system-tray)
   - [Tray Icon](#tray-icon)
   - [Right-Click Menu](#right-click-menu)
   - [Minimize to Tray](#minimize-to-tray)
5. [Embedded API](#embedded-api)
   - [Architecture](#architecture)
   - [Port Configuration](#port-configuration)
   - [Accessing the API Directly](#accessing-the-api-directly)
   - [API Key](#api-key)
6. [Window Management](#window-management)
   - [Single Instance Enforcement](#single-instance-enforcement)
   - [Window Geometry](#window-geometry)
   - [Focus Existing Window](#focus-existing-window)
7. [Updates](#updates)
   - [Current Status](#current-status)
   - [Checking for New Versions](#checking-for-new-versions)
8. [Troubleshooting](#troubleshooting)
   - [Port Conflicts](#port-conflicts)
   - [Missing WebView2 (Windows)](#missing-webview2-windows)
   - [Missing webkit2gtk (Linux)](#missing-webkit2gtk-linux)
   - [Won't Start](#wont-start)
   - [Dashboard Not Loading](#dashboard-not-loading)

---

## Overview

Brainiak Desktop is a Tauri v2 shell that wraps the Brainiak Memory System
dashboard (a React 19 SPA built with Vite 7) inside a native window with a
system tray icon. The desktop app starts an embedded REST API server on port
**7747** in a background thread, then loads the dashboard frontend from the
bundled `dashboard/dist` directory.

| Property           | Value                        |
|--------------------|------------------------------|
| App Name           | Brainiak                     |
| Version            | 0.3.0                        |
| Bundle Identifier  | `ai.brainiak.desktop`        |
| Framework          | Tauri v2                     |
| Frontend           | React 19 / Vite 7            |
| Backend Runtime    | Rust (embedded tokio)        |
| API Port           | 7747 (loopback only)         |
| License            | Apache-2.0                   |

---

## Installation

### System Requirements

| Platform   | Minimum Requirements                                           |
|------------|---------------------------------------------------------------|
| **Windows**| Windows 10 1803+, Windows 11; WebView2 Runtime (pre-installed on Windows 11) |
| **Linux**  | GTK 3.18+, webkit2gtk-4.1+, libsoup 3.0+, glib 2.56+         |
| **macOS**  | macOS 10.15+ (Catalina); WebKit (built-in)                    |

All platforms require a 64-bit CPU and at least 256 MB of free RAM.

### Windows

1. Download the latest `.msi` installer from the
   [GitHub Releases](https://github.com/brainiak-ai/brainiak-memory-system/releases)
   page.
2. Double-click the `.msi` file and follow the installation wizard.
3. Once installed, launch **Brainiak** from the Start Menu or desktop shortcut.

> **Note:** WebView2 is pre-installed on Windows 11. On Windows 10, the
> installer may prompt you to install it automatically. If not, download it
> from [Microsoft](https://developer.microsoft.com/en-us/microsoft-edge/webview2/).

### Linux

1. Download the latest `.AppImage` from
   [GitHub Releases](https://github.com/brainiak-ai/brainiak-memory-system/releases).
2. Make the AppImage executable:
   ```bash
   chmod +x Brainiak-*.AppImage
   ```
3. Run it:
   ```bash
   ./Brainiak-*.AppImage
   ```

**Installing webkit2gtk (Debian/Ubuntu):**
```bash
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev
```

**Installing webkit2gtk (Fedora):**
```bash
sudo dnf install webkit2gtk4.1
```

### macOS

1. Download the latest `.dmg` file from
   [GitHub Releases](https://github.com/brainiak-ai/brainiak-memory-system/releases).
2. Open the `.dmg` and drag **Brainiak** into your Applications folder.
3. Launch from Applications or Spotlight.

> macOS may show an "unidentified developer" warning on first launch.
> Right-click the app and select **Open** to bypass this warning.

---

## First Run

### Initial Launch

When you start Brainiak Desktop for the first time, it:

1. Creates the `~/.brainiak/` directory with the following subdirectories:
   - `global` — global configuration and state
   - `workspaces` — per-workspace data
   - `logs` — application logs
   - `secrets` — encrypted secrets (API keys, tokens)
   - `audit` — audit trail entries
2. Starts the embedded REST API server on `127.0.0.1:7747`.
3. Opens the dashboard window (1280 × 800, centered on screen).

The API server waits until port 7747 is ready before the WebView loads,
preventing "Failed to fetch" errors on the first render.

### Workspace Configuration

Inside the dashboard, navigate to the **Workspaces** page to:

- Create your first workspace by giving it a name.
- Configure model providers (OpenAI, Anthropic, etc.) under **Model Providers**.
- Set up subagent definitions under **Subagents**.

All workspace data is stored under `~/.brainiak/workspaces/`.

### Connecting to the API

The dashboard automatically connects to the embedded API at
`127.0.0.1:7747`. The frontend retrieves its bearer token automatically via
the `get_api_key` Tauri command — you never need to copy or paste an API key
manually.

---

## System Tray

### Tray Icon

Once Brainiak is running, a tray icon appears in your system tray (Windows) or
menu bar (macOS/Linux). The tooltip reads **"Brainiak — click to show/hide"**.

The icon is the same as the application window icon (available in `.ico`,
`32x32`, `128x128`, and `256x256` formats).

### Right-Click Menu

Right-clicking the tray icon opens a context menu with three options:

| Menu Item        | Action                                               |
|------------------|------------------------------------------------------|
| **Show Dashboard** | Brings the main window to the front and focuses it. |
| **Open DevTools**  | Opens the Tauri DevTools window (Chromium DevTools) for debugging the dashboard frontend. |
| **Quit Brainiak**  | Exits the application completely (calls `std::process::exit(0)`). |

### Minimize to Tray

Closing the main window (clicking the X button) does **not** quit the
application. Instead:

- The window is hidden.
- The API server continues running in the background.
- The tray icon remains active.

To quit completely, use **Quit Brainiak** from the tray menu.

---

## Embedded API

### Architecture

Brainiak Desktop runs the full Brainiak REST API inside the desktop process.
The architecture is:

```
┌──────────────────────────────────────────────────┐
│                Brainiak Desktop                  │
│                                                   │
│   ┌──────────────────────┐                       │
│   │   Tauri WebView      │  <-- Dashboard (React)│
│   │   (dashboard/dist)   │                       │
│   └────────┬─────────────┘                       │
│            │ HTTP (127.0.0.1:7747)               │
│   ┌────────▼─────────────┐                       │
│   │   Embedded API       │  <-- brainiak-api     │
│   │   (tokio runtime)    │     crate             │
│   └────────┬─────────────┘                       │
│            │ SQLite                              │
│   ┌────────▼─────────────┐                       │
│   │   brainiak-storage   │  <-- storage crate    │
│   │   (auth.db)          │                       │
│   └──────────────────────┘                       │
└──────────────────────────────────────────────────┘
```

The API is started in a **background thread** using a separate tokio runtime.
A panic-catching wrapper prevents a crash in the API thread from silently
killing the backend while leaving the desktop window alive.

### Port Configuration

The API server binds exclusively to **127.0.0.1:7747** (loopback only). This
is hard-coded in the desktop binary and is **not user-configurable** through
the desktop settings at this time.

Port 7747 aligns with the CLI and dashboard ecosystem. If you need to change
it, you can set the `BRAINIAK_PORT` environment variable before launching the
CLI or dashboard — the desktop app always uses 7747.

### Accessing the API Directly

Since the API runs on localhost, you can call it directly with any HTTP client
while Brainiak Desktop is running:

```bash
# Ping the API
curl http://127.0.0.1:7747/api/v1/ping

# List workspaces (requires API key)
curl -H "Authorization: Bearer <your-api-key>" \
  http://127.0.0.1:7747/api/v1/workspaces
```

### API Key

The API key is auto-generated on first run and stored in the database
(`~/.brainiak/auth.db`). Each time the desktop app starts, it reads or creates
the key. The frontend retrieves it at runtime via the `get_api_key` Tauri
command, so you never need to manually find or copy it.

---

## Window Management

### Single Instance Enforcement

Brainiak Desktop enforces a single-instance policy. When you launch a second
instance:

1. The new instance tries to open a TCP connection to `127.0.0.1:7747`.
2. If it succeeds, it sends an HTTP GET with `?action=show` to signal the
   existing instance to show its window.
3. The new instance exits immediately.

This prevents duplicate tray icons and the black-screen bug caused by a second
instance failing to bind the API port.

### Window Geometry

| Property    | Value  |
|-------------|--------|
| Width       | 1280   |
| Height      | 800    |
| Min Width   | 900    |
| Min Height  | 600    |
| Centered    | Yes    |
| Resizable   | Yes    |
| Decorations | Yes    |

The window is a standard OS-decorated window with title bar, minimize,
maximize, and close buttons.

### Focus Existing Window

Three actions bring the window to the foreground:

- **Left-click** the tray icon — toggles show/hide.
- **Show Dashboard** from the tray right-click menu.
- Launching a second instance (the existing window pops up instead).

On Windows, the App User Model ID is set to `ai.brainiak.Brainiak` so Task
Manager groups the process under "Brainiak" rather than the generic "WebView2
Manager" label.

---

## Updates

### Current Status

Brainiak Desktop does **not** currently have built-in auto-update
functionality. You need to check for and install updates manually.

### Checking for New Versions

1. Visit the [GitHub Releases](https://github.com/brainiak-ai/brainiak-memory-system/releases)
   page.
2. Compare the latest release version with your installed version (visible in
   the app title or in `tauri.conf.json` → `version`).
3. Download the appropriate installer for your platform.
4. Install over your existing installation — your data in `~/.brainiak/` is
   preserved.

---

## Troubleshooting

### Port Conflicts

**Symptom:** The app starts but the dashboard shows errors or takes very long
to load.

**Cause:** Another process is already listening on port 7747 (another Brainiak
instance, or an unrelated service).

**Solution:**
1. Check what is using port 7747:
   ```bash
   # Windows
   netstat -ano | findstr :7747

   # Linux / macOS
   lsof -i :7747
   ```
2. Stop the conflicting process, or kill it:
   ```bash
   # Windows (replace PID with the process ID from netstat)
   taskkill /PID <PID> /F

   # Linux / macOS
   kill -9 <PID>
   ```
3. Restart Brainiak Desktop.

The app also has a built-in 10-second wait when port 7747 is in use, which
gives the TIME_WAIT state a chance to clear before it retries.

### Missing WebView2 (Windows)

**Symptom:** The app launches but shows a blank white window, or fails to
start entirely.

**Cause:** WebView2 Runtime is not installed. This is required by Tauri to
render the dashboard.

**Solution:**
- Windows 11: WebView2 is pre-installed. Ensure Windows is up to date.
- Windows 10: Download and install the
  [WebView2 Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/)
  (Evergreen Standalone Installer).
- Alternatively, install Microsoft Edge, which bundles the runtime.

### Missing webkit2gtk (Linux)

**Symptom:** The AppImage fails to launch, or you see errors about
`libwebkit2gtk`.

**Cause:** The `webkit2gtk` library is not installed on your system.

**Solution:**

**Debian / Ubuntu:**
```bash
sudo apt update
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev
```

**Fedora:**
```bash
sudo dnf install webkit2gtk4.1
```

**Arch Linux:**
```bash
sudo pacman -S webkit2gtk-4.1
```

### Won't Start

**Symptom:** Double-clicking the app icon does nothing, or the process exits
immediately.

**Possible causes and fixes:**

1. **Another instance is already running.** Check your system tray — if
   Brainiak is already running, clicking the icon again will focus the
   existing window. If you see a "another instance is already running" message
   in the terminal, close the other instance first.

2. **Corrupt `~/.brainiak/` directory.** Try renaming it and restarting:
   ```bash
   mv ~/.brainiak ~/.brainiak.backup
   ```
   A fresh `~/.brainiak/` directory will be created on next launch. You can
   restore files from the backup if needed.

3. **Check logs.** Brainiak Desktop prints diagnostic messages to stderr. If
   you launched from a terminal, look for `brainiak-desktop:` prefixed
   messages. The logs directory under `~/.brainiak/logs/` may also contain
   useful information.

4. **Missing shared libraries (Linux).** Run from a terminal and check for
   missing library errors. Install the required libraries listed in the
   [Installation — Linux](#linux) section.

### Dashboard Not Loading

**Symptom:** The application window opens but shows "Failed to fetch" errors
or a blank screen.

**Cause:** The API server has not finished starting before the WebView tried
to load the dashboard. This is normally handled by a 5-second polling loop.

**Solution:**
1. Wait a few seconds — the API should be ready within 5 seconds.
2. If the issue persists, check the terminal output for API-related errors.
3. Ensure port 7747 is not blocked by a firewall or another application.
4. Try closing and reopening the window from the tray menu.

---

> **Note:** This guide reflects the Brainiak Desktop app as of version 0.3.0.
> Features and behavior may change in future releases. Always refer to the
> [GitHub repository](https://github.com/brainiak-ai/brainiak-memory-system)
> for the most up-to-date information.