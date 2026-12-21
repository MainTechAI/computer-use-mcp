<img src="assets/icon.svg" width="64" height="64" alt="">

# Computer Use MCP for T3 Code

[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-support-FFDD00?logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/maintechai)

A **local native Computer Use MCP server** for [T3 Code](https://github.com/pingdotgg/t3code) giving every coding agent in T3 Code (**Claude, Codex, Antigravity, OpenCode, Grok Build, Kiro**) full DPI-aware desktop control — **mouse movement, clicks, drags, scrolling, Unicode keyboard input, shortcut chords, screenshots with cursor crosshair, high-res region zoom, window management, clipboard, and native UI Automation accessibility inspection** — with **zero C++ native build tools (`node-gyp`) required**.

Works out of the box on **Windows 10/11**, **macOS**, and **Linux** (X11/Wayland).

An optional [Rust server](rust/README.md) exposes the same 11 tools and implements Windows screenshots, zoom, status, and window queries directly in Rust. The npm package continues to run the TypeScript server.

---

## Why This Exists

- **T3 Code `main`** currently has browser preview (`preview_*`), mobile simulators/emulators (`device_*`), and user-triggered **SnapShots**, but no built-in native desktop mouse/keyboard control.
- **Claude Code's built-in `computer-use` MCP** and T3 Code's open PR ([pingdotgg/t3code#51076](https://github.com/pingdotgg/t3code/pull/51076)) are **macOS-only**.
- This local stdio MCP server fills the gap immediately across **Windows, macOS, and Linux** via T3 Code's **Settings → Tools** (`t3_mcp_server_update` / `~/.t3/userdata/settings.json`), while serving as a clean blueprint for adding a Windows/Linux driver upstream to `pingdotgg/t3code`.

See [docs/RESEARCH_AND_ARCHITECTURE.md](docs/RESEARCH_AND_ARCHITECTURE.md) and [docs/T3_CODE_INTEGRATION.md](docs/T3_CODE_INTEGRATION.md) for the full research notes and upstream PR plan.

---

## Key Features

- **Background control** lets an agent operate accessible controls in a specific window while you keep using the desktop. It never moves the pointer, requests focus, or falls back to global input. [See the example and platform requirements](#background-control).

- **Zero `node-gyp` / MSVC Hassle**: Uses a persistent Per-Monitor DPI v2 aware Win32 + GDI+ + UI Automation worker on Windows (~5–30ms per input action, ~140ms per 1280×720 JPEG capture), native Swift/CoreGraphics + `screencapture`/`sips` on macOS, and `xdotool`/`scrot`/`grim`/`wmctrl` on Linux.
- **Automatic DPI & Coordinate Mapping**: Captures screenshots downscaled for vision models (default `1280px` wide JPEG q85) and automatically maps `(x, y)` coordinates from the last screenshot (including multi-monitor negative offsets and zoomed crops) back into exact physical screen pixels.
- **Cursor Crosshair Overlay**: Draws a high-contrast crosshair on screenshots (`showCursor: true`) so agents always see exact cursor position.
- **1:1 High-Res Zoom (`computer_zoom`)**: Crops any `[x1, y1, x2, y2]` box at full native PNG resolution for reading tiny UI text/buttons.
- **Fast Multi-Step Batches (`computer_batch`)**: Execute up to 20 actions (focus → click → `ctrl+a` → type → Enter → wait → screenshot) in a single MCP round-trip.
- **Native Accessibility Tree (`computer_ui_tree`)**: Reads UI Automation, macOS Accessibility or X11 AT-SPI controls with password protection, window-aware `@img` coordinates and optional diffs.
- **Built-In Safety Guardrails**:
  - Default blocklist prevents driving password managers (`1password`, `bitwarden`, `keepass`, `dashlane`, `lastpass`, `credentialuibroker`).
  - Optional **emergency failsafe corner** (`COMPUTER_USE_FAILSAFE_CORNER=true`): move your mouse to top-left `(0, 0)` to immediately halt agent input.
  - Optional app allowlist (`COMPUTER_USE_ALLOWED_APPS`) and dry-run mode (`COMPUTER_USE_DRY_RUN=true`).

---

## Quick Start

```bash
git clone https://github.com/MainTechAI/computer-use-mcp-t3-code.git
cd computer-use-mcp-t3-code
npm install
npm run build

# Run self-test diagnostics (displays, DPI awareness, active window, live screenshot timing)
npm run doctor

# Print ready-to-paste T3 Code settings.json snippet
node dist/index.js --print-t3-config

# Install desktop-control instructions & SKILL.md across Claude Code, Codex, and Antigravity
npm run install-agent-docs
```

---

## Share Instructions & Skill Across All Providers (Claude, Codex, Antigravity)

T3 Code exposes the `desktop-control` server through MCP tool discovery. The optional installer also adds instructions and a skill to your agent config files. The skill keeps its existing `computer-use` directory so upgrades update it in place.

```bash
# Install into Claude (~/.claude), Codex (~/.codex), and Antigravity (~/.gemini)
npm run install-agent-docs

# Also install into every T3 Code project folder under ~/.t3/projects/*
node dist/index.js --install-agent-docs --all-t3-projects

# Also install AGENTS.md, CLAUDE.md, and .agents/skills/computer-use/SKILL.md into one project
node dist/index.js --install-agent-docs --targets=all --project-dir=/path/to/repo

# Preview without writing
node dist/index.js --install-agent-docs --dry-run

# Remove only the managed instructions and skills, preserving other rules
npm run uninstall-agent-docs
```

Managed sections are wrapped in `<!-- computer-use-mcp:start -->` / `<!-- computer-use-mcp:end -->`, so re-running updates in place without duplicating content and uninstalling never deletes your existing rules.

---

## Install in T3 Code

Register this server as **`desktop-control`**. Claude Code can disable a custom server registered as `computer-use`.

**Upgrading an existing installation?** Rename the old entry in **Settings → Tools** to `desktop-control`. Keep its command, arguments and environment variables. If you installed agent instructions, rerun the installer with the same targets after rebuilding. Reconnect your agent session. The `computer_*` tool names stay the same.

### Option 1: Via T3 Code Settings UI (Recommended)
1. Open **T3 Code → Settings → Tools → Add MCP Server**.
2. Set:
   - **Name**: `desktop-control`
   - **Command**: `node` (or full path to your `node` binary)
   - **Args**: `["C:/path/to/computer-use-mcp-t3-code/dist/index.js"]`
   - **Env** (optional):
     - `COMPUTER_USE_FAILSAFE_CORNER=true`
     - `COMPUTER_USE_MAX_WIDTH=1280`
3. Reconnect the MCP server and start a fresh agent session. Check that the provider lists all 11 `computer_*` tools.

### Option 2: Ask Your T3 Code Agent to Install It
In any T3 Code thread, ask:
> *"Use `t3_mcp_server_update` to register my local MCP server as `desktop-control` with command `node` and argument `<abs-path>/dist/index.js`."*

### Option 3: Edit `~/.t3/userdata/settings.json` Directly
Add under `mcpServers` (or run `node dist/index.js --print-t3-config` to print the exact paths for your machine):

```json
{
  "mcpServers": {
    "desktop-control": {
      "command": "node",
      "args": ["C:/Users/<you>/.t3/projects/computer-use-mcp-t3-code/dist/index.js"],
      "env": {
        "COMPUTER_USE_FAILSAFE_CORNER": "true",
        "COMPUTER_USE_MAX_WIDTH": "1280"
      }
    }
  }
}
```

> **Note:** New agent sessions pick up the added MCP server automatically on their next start.

---

## Background control

Use `computer_windows` with `action: "list"` to get the exact ID of a visible, non-minimized window. Ask `computer_background` to inspect it. Each control lists the actions the app exposes. Copy the control's `ref` into the next call. These example IDs will differ on your desktop.

```jsonl
{"windowId":"12345","action":"inspect"}
{"windowId":"12345","action":"setValue","ref":"83ac102f-1","text":"Meeting notes"}
{"windowId":"12345","action":"invoke","ref":"83ac102f-2"}
{"windowId":"12345","action":"inspect"}
```

`setValue` replaces the entire field. An empty string clears it. Use `invoke` for buttons, `toggle` for checkboxes and `select` for supported Windows selection items. Refs expire after 60 seconds or the next inspection of that window, including a new page. The session retains up to 16 windows and evicts the oldest inspection first. A changed window identity, title or control can invalidate a ref earlier.

To search a dense window, send `{"windowId":"12345","action":"inspect","roles":["Button"],"query":"Save","maxControls":10}`. The native helper filters before paging. Pass `nextOffset` back as `offset` with the same filters and page size. Each page reads the current UI, so results can shift. For dense WinForms windows and standard Windows dialogs, the worker can reuse the most recent list of native child controls for 15 seconds. It checks the ordered window handles and refreshes properties and actions on each request. A changed layout triggers a fresh walk. A page contains up to 250 matches. `scanTruncated: true` means the scan is incomplete, either because it reached the 2,500-node limit or because web content was still loading. Chromium and Electron apps build their accessibility tree only once something reads the window, so on Windows the first scan can wait up to two seconds for page content. Counts cover only the scanned controls.

To verify an action, include a condition in the same request.

```json
{"windowId":"12345","action":"invoke","ref":"83ac102f-2","verify":{"untilText":"Saved","timeoutMs":3000}}
```

Use the same conditions inside `verify` or directly on `computer_wait`. The `untilText` selector matches part of an accessible name, ignoring case. Pick a distinctive name. The selector and state checks must match the same visible, enabled control. Password controls are excluded.

| Condition | Example |
| --- | --- |
| Exact field value, including spaces and case | `{"untilText":"Input","value":"Meeting notes"}` |
| Cleared field | `{"untilText":"Input","value":""}` |
| Checkbox state, also shown in `computer_ui_tree` diffs | `{"untilText":"Option","toggleState":"On"}` |
| No visible control with this name | `{"untilText":"Saving","absent":true}` |

Values are limited to 160 characters. Truncated values never satisfy an exact check. Toggle states are `On`, `Off` and `Indeterminate`. Use `absent` on its own with `untilText`. Disabled controls still count as present. A partial scan or closed window cannot confirm disappearance.

`dispatched` confirms the native call completed. `verified` reports whether the condition was observed in that window. Choose a condition that becomes true after the action. An existing match also counts. A timeout sets `timedOut: true` and returns `observed`, the current name, role, enabled state, value and toggle state of the closest matching control, or `null` if no visible control has that name. A failed read returns `verificationError`. In either case inspect the current state before repeating an action. Dry runs skip dispatch and verification.

| Platform | Requirements |
| --- | --- |
| Windows | UI Automation, with targeted messages and MSAA for common native controls. Elevated apps may refuse actions. |
| macOS | Swift, Accessibility and Screen Recording access. The window needs a unique title and frame match. |
| Linux | X11, `wmctrl`, `xdotool`, Python 3 and `python3-pyatspi`. The app must expose AT-SPI controls and a unique title within its process. Wayland sessions are unsupported for this tool. |

The tool checks the target app against your allowlist and blocklist and honors dry-run and the emergency corner. Never enter credentials. Custom canvases, hover, drag and arbitrary keyboard shortcuts are outside this mode. An app can still raise a dialog or activate itself. Chromium and Electron apps come to the front when `setValue` edits a field. `focusChanged` and `cursorChanged` compare observations before and after the action, including your own activity. Neither is reset automatically.

## Exposed MCP Tools (11)

| Tool | Purpose |
| --- | --- |
| `computer_status` | Displays, DPI scale factors, virtual desktop bounds, cursor position, active window, OS permissions, safety policy |
| `computer_screenshot` | Capture primary display, specific display, all displays, or a window (`text` metadata → `image` content block) |
| `computer_zoom` | Crop and capture `[x1, y1, x2, y2]` at full native PNG resolution and re-anchor coordinate space |
| `computer_mouse` | `move`, `click`/`left_click`, `right_click`, `middle_click`, `double_click`, `triple_click`, `down`, `up`, `drag`, `scroll` |
| `computer_keyboard` | `type` (Unicode-safe), `press` (keys & chords like `ctrl+shift+p`, `alt+tab`, `win+r`), `down`, `up`, `hold` |
| `computer_batch` | Run up to 20 sequential actions (`focus_window`, `move`, `click`, `drag`, `scroll`, `type`, `press`, `wait`) + optional closing screenshot |
| `computer_windows` | `list`, `active`, `focus`, `minimize`, `maximize`, `restore`, `resize`, `close`, `launch` (matches by `windowId`, `title`, or `processName`) |
| `computer_ui_tree` | Native UI Automation / accessibility tree with `@screen` & `@img` click centers and redacted password fields |
| `computer_background` | Inspect and operate a window's accessible controls without global mouse or keyboard input |
| `computer_clipboard` | `get` / `set` system clipboard plain text |
| `computer_wait` | Wait 50–10000ms or check a named control’s presence, value, toggle state or disappearance |

---

## Environment Variables (Safety & Tuning)

| Variable | Default | Description |
| --- | --- | --- |
| `COMPUTER_USE_FAILSAFE_CORNER` | `false` | Set `true` to block all mouse/keyboard input whenever the mouse is at top-left `(<=2, <=2)` |
| `COMPUTER_USE_ALLOWED_APPS` | *(empty = all)* | Optional CSV allowlist of process names or window title substrings (e.g. `notepad,chrome,code`) |
| `COMPUTER_USE_BLOCKED_APPS` | `1password,bitwarden,keepass,dashlane,lastpass,credentialuibroker` | CSV blocklist of apps the agent may never focus or send input to |
| `COMPUTER_USE_MAX_WIDTH` | `1280` | Default maximum width of screenshots in pixels |
| `COMPUTER_USE_MAX_BATCH_STEPS` | `20` | Maximum actions permitted in a single `computer_batch` call (1–50) |
| `COMPUTER_USE_DRY_RUN` | `false` | Set `true` to validate and log input actions without injecting OS events |

---

## Development & Testing

```bash
npm run typecheck   # TypeScript strict type check
npm test            # Vitest unit + in-memory MCP protocol integration suite
npm run build       # Compile TypeScript -> dist/
node test/background-windows.mjs  # Optional live Windows fixture. Leave the mouse idle during the test.
node dist/index.js --probe  # Check a new stdio session without capturing the desktop
npm run doctor      # Live native OS driver & screenshot self-test
```

---

## License

[MIT](LICENSE)


### When a thread cannot see desktop tools

Run `node dist/index.js --probe` from the built project. It starts a fresh client, negotiates stdio, lists tools and requests native status without printing window titles. If this succeeds but an agent lacks tools, check that its provider has `desktop-control` enabled and reconnect the session. A local probe cannot inspect an existing provider session.

For a transition, try `computer_wait({ untilText: "Save", ms: 3000, screenshotAfter: false })`. The wait uses an explicit `windowId`, then the last window capture, otherwise the foreground window. Only foreground polling aborts on a focus change. A closing screenshot refreshes the full target window so a following zoom stays on that window. Set `screenshotAfter: false` to preserve the exact previous mapping. A native accessibility read can outlast the polling deadline.

Window image coordinates are valid only for the captured window and bounds. If the point is covered, use `computer_background` with an exact ID. Image-based mouse actions and batch steps check the target at dispatch, including both drag endpoints. Explicit `coordSpace: "screen"` uses the physical desktop. Overlapping X11 windows are treated as ambiguous. The desktop can still change after a check.

For repeated observations use `computer_ui_tree({ windowId: "12345", diff: true })`. The first call returns a full tree. Subsequent calls show added and removed lines, with changes represented as a removal and an addition. The session keeps eight complete snapshots keyed by window, filters and coordinate mapping. Truncated results reset the baseline. Accessible names and roles depend on the platform and app. macOS and X11 require the same dependencies as background control.

On tool errors, read `structuredContent.error.code` and `hint` alongside the text. For example, `stale_ref` calls for another inspection, `stale_capture` for a new screenshot and `window_occluded` for background controls. Respect `policy_denied` and never automatically replay an action after a failure.
