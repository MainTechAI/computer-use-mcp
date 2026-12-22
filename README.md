<img src="assets/icon.svg" width="64" height="64" alt="">

# Computer Use MCP for T3 Code

[![Buy Me a Coffee](https://img.shields.io/badge/Buy%20Me%20a%20Coffee-support-FFDD00?logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/maintechai)

A **local native Computer Use MCP server** for [T3 Code](https://github.com/pingdotgg/t3code) giving every coding agent in T3 Code (**Claude, Codex, Antigravity, OpenCode, Grok Build, Kiro**) full DPI-aware desktop control — **mouse movement, clicks, drags, scrolling, Unicode keyboard input, shortcut chords, screenshots with cursor crosshair, high-res region zoom, window management, clipboard, and native UI Automation accessibility inspection**. The server is written in Rust and needs no Node runtime.

Works out of the box on **Windows 10/11**, **macOS**, and **Linux** (X11/Wayland).

---

## Why This Exists

- **T3 Code `main`** currently has browser preview (`preview_*`), mobile simulators/emulators (`device_*`), and user-triggered **SnapShots**, but no built-in native desktop mouse/keyboard control.
- **Claude Code's built-in `computer-use` MCP** and T3 Code's open PR ([pingdotgg/t3code#51076](https://github.com/pingdotgg/t3code/pull/51076)) are **macOS-only**.
- This local stdio MCP server fills the gap immediately across **Windows, macOS, and Linux** via T3 Code's **Settings → Tools** (`t3_mcp_server_update` / `~/.t3/userdata/settings.json`), while serving as a clean blueprint for adding a Windows/Linux driver upstream to `pingdotgg/t3code`.

See [docs/RESEARCH_AND_ARCHITECTURE.md](docs/RESEARCH_AND_ARCHITECTURE.md) and [docs/T3_CODE_INTEGRATION.md](docs/T3_CODE_INTEGRATION.md) for the full research notes and upstream PR plan.

---

## Key Features

- **Background control** lets an agent operate accessible controls in a specific window while you keep using the desktop. It never moves the pointer, requests focus, or falls back to global input. [See the example and platform requirements](#background-control).

- **Native on each platform**: See [how desktop operations run](#platform-support) on Windows, macOS and Linux.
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

You need a recent stable [Rust toolchain](https://rustup.rs) with the native linker for your OS, plus the [platform prerequisites](#platform-support).

```bash
git clone https://github.com/MainTechAI/computer-use-mcp-t3-code.git
cd computer-use-mcp-t3-code
cargo build --manifest-path rust/Cargo.toml --release --locked

# Check displays, a small capture and the native worker
rust/target/release/desktop-control --check

# Print a ready-to-paste T3 Code settings.json snippet
rust/target/release/desktop-control --print-t3-config

# Install desktop-control instructions & SKILL.md across Claude Code, Codex, and Antigravity
rust/target/release/desktop-control --install-agent-docs
```

On Windows the executable is `rust\target\release\desktop-control.exe`. It loads helper scripts from this checkout, so keep the checkout in place. If you move the binary or use a custom Cargo target directory, set `DESKTOP_CONTROL_REPO` to the absolute path of the checkout in the server environment.

---

## Share Instructions & Skill Across All Providers (Claude, Codex, Antigravity)

T3 Code exposes the `desktop-control` server through MCP tool discovery. The optional installer also adds instructions and a skill to your agent config files. The skill keeps its existing `computer-use` directory so upgrades update it in place.

```bash
# Install into Claude (~/.claude), Codex (~/.codex), and Antigravity (~/.gemini)
desktop-control --install-agent-docs

# Also install into every T3 Code project folder under ~/.t3/projects/*
desktop-control --install-agent-docs --all-t3-projects

# Also install AGENTS.md, CLAUDE.md, and .agents/skills/computer-use/SKILL.md into one project
desktop-control --install-agent-docs --targets=all --project-dir=/path/to/repo

# Preview without writing
desktop-control --install-agent-docs --dry-run

# Remove only the managed instructions and skills, preserving other rules
desktop-control --uninstall-agent-docs
```

Managed sections are wrapped in `<!-- computer-use-mcp:start -->` / `<!-- computer-use-mcp:end -->`, so re-running updates in place without duplicating content and uninstalling never deletes your existing rules.

---

## Install in T3 Code

Register this server as **`desktop-control`**. Claude Code can disable a custom server registered as `computer-use`.

**Upgrading from the Node version?** Point the entry's command at the Rust executable, clear its arguments and keep its environment variables. Rename an old `computer-use` entry to `desktop-control`. If you installed agent instructions, rerun the installer with the same targets after rebuilding. Reconnect your agent session. The `computer_*` tool names stay the same.

### Option 1: Via T3 Code Settings UI (Recommended)
1. Open **T3 Code → Settings → Tools → Add MCP Server**.
2. Set:
   - **Name**: `desktop-control`
   - **Command**: the full path to `rust/target/release/desktop-control` (`desktop-control.exe` on Windows)
   - **Args**: none
   - **Env** (optional):
     - `COMPUTER_USE_FAILSAFE_CORNER=true`
     - `COMPUTER_USE_MAX_WIDTH=1280`
3. Reconnect the MCP server and start a fresh agent session. Check that the provider lists all 11 `computer_*` tools.

### Option 2: Ask Your T3 Code Agent to Install It
In any T3 Code thread, ask:
> *"Use `t3_mcp_server_update` to register my local MCP server as `desktop-control` with command `<abs-path>/rust/target/release/desktop-control` and no arguments."*

### Option 3: Edit `~/.t3/userdata/settings.json` Directly
Add under `mcpServers` (or run `desktop-control --print-t3-config` to print the exact path for your machine):

```json
{
  "mcpServers": {
    "desktop-control": {
      "command": "C:/Users/<you>/.t3/projects/computer-use-mcp-t3-code/rust/target/release/desktop-control.exe",
      "args": [],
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

## Platform support

| OS | How desktop operations run | Prerequisites |
| --- | --- | --- |
| Windows 10/11 | Rust calls Win32 for status, windows, screenshots and zoom. Input, clipboard, accessibility and window changes use a persistent [PowerShell worker](native/windows/worker.ps1), started on demand. | None beyond the build tools |
| macOS | Rust runs the [desktop](native/macos/desktop.swift) and [accessibility](native/macos/background.swift) Swift helpers, `screencapture`, `sips` and `osascript`. | Xcode command line tools. Accessibility and Screen Recording access. |
| Linux X11 | Rust runs `xdotool`, `wmctrl`, `scrot` and `xclip`, with a [Python AT-SPI helper](native/linux/background.py) for accessibility. | Those tools, `python3-pyatspi`, and ImageMagick for scaled JPEG captures |
| Linux Wayland | Screenshots use `grim` and the clipboard uses `wl-clipboard`. Input needs `xdotool`. Accessibility is unsupported. | `grim`, `wl-clipboard` |

Requests run one at a time. A native call that times out fails the request. Inspect the result before repeating any action that might have taken effect. The server caps requests at 8 MiB and Windows output images at 32 million pixels. Window capture on Windows uses `PrintWindow`, so covered windows show their own contents. Linux captures the visible screen rectangle.

## Background control

Use `computer_windows` with `action: "list"` to get the exact ID of a visible, non-minimized window. Ask `computer_background` to inspect it. Each control lists the actions the app exposes. Copy the control's `ref` into the next call. These example IDs will differ on your desktop.

```jsonl
{"windowId":"12345","action":"inspect"}
{"windowId":"12345","action":"setValue","ref":"kqd1","text":"Meeting notes"}
{"windowId":"12345","action":"invoke","ref":"kqd2"}
```

`inspect` returns one line per control: ref, role, name, value and the actions it accepts.

```text
Window 12345: 2 controls
kqd1 Edit "Title" = "" [setValue]
kqd2 Button "Save" [invoke]
```

An action reports what it changed in the window, so another inspection is often unnecessary. The server waits for the first change and up to about 0.6 seconds for the window to settle, plus the time needed to read it.

```json
{"windowId":"12345","ref":"kqd2","action":"invoke","dispatched":true,"changes":["- Text \"Not saved\"","+ Text \"Saved\""],"focusChanged":false,"cursorChanged":false}
```

`changes` holds up to 20 lines and `moreChanges` counts the rest. `changesIncomplete` marks windows too large to compare fully. `newWindows` lists windows that opened meanwhile, such as a dialog, and can include ones from other apps. `changesError` means the window could not be read afterwards, for example because it closed. An empty list means nothing visible changed yet.

`setValue` replaces the entire field. An empty string clears it. Use `invoke` for buttons, `toggle` for checkboxes and `select` for supported Windows selection items. Refs expire 60 seconds after the last inspection that listed the control. Further inspections, pages and narrower searches keep earlier refs, and a control that is listed again keeps its ref. The session retains up to 16 windows and evicts the oldest inspection first. A changed window identity, title or control can invalidate a ref earlier.

To search a dense window, send `{"windowId":"12345","action":"inspect","roles":["Button"],"query":"Save","maxControls":10}`. The native helper filters before paging. If there are more matches, the last line gives the `offset` for the next page. Use it with the same filters and page size. A search without matches lists the roles the window does have. Each page reads the current UI, so results can shift. For dense WinForms windows and standard Windows dialogs, the worker can reuse the most recent list of native child controls for 15 seconds. It checks the ordered window handles and refreshes properties and actions on each request. A changed layout triggers a fresh walk. A page contains up to 250 matches. A line starting with `Incomplete scan` means controls may be missing, either because it reached the 2,500-node limit or because web content was still loading. Chromium and Electron apps build their accessibility tree only once something reads the window, so on Windows the first scan can wait up to two seconds for page content. Counts cover only the scanned controls. Controls drawn by another process inside the window are included on Windows, such as WebView2 pages and Store apps, unless that process is on the blocklist.

To wait for a specific or slower result, include a condition in the same request.

```json
{"windowId":"12345","action":"invoke","ref":"kqd2","verify":{"untilText":"Saved","timeoutMs":3000}}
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

Run these from the `rust` folder. There is nothing else to install on Windows.

```bash
cargo fmt --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release

# Real desktop reads, a zoom and the worker check. No input is sent.
cargo test --release --test stdio -- --ignored
# Live Windows fixture windows. Leave the mouse idle during the test.
cargo test --release --test background -- --ignored --nocapture
```

The unit tests use a simulated desktop. [tools.json](rust/tools.json) is the MCP tool contract that the server publishes and validates against, and [keys.json](rust/keys.json) holds the key aliases. Edit them directly. The agent docs commands install this repository's own [AGENTS.md](AGENTS.md) block and [SKILL.md](.agents/skills/computer-use/SKILL.md).

---

## License

[MIT](LICENSE)


### When a thread cannot see desktop tools

Run `desktop-control --probe`. It requests native status without printing window titles. If this succeeds but an agent lacks tools, check that its provider has `desktop-control` enabled and reconnect the session. A local probe cannot inspect an existing provider session.

For a transition, try `computer_wait({ untilText: "Save", ms: 3000, screenshotAfter: false })`. The wait uses an explicit `windowId`, then the last window capture, otherwise the foreground window. Only foreground polling aborts on a focus change. A closing screenshot refreshes the full target window so a following zoom stays on that window. Set `screenshotAfter: false` to preserve the exact previous mapping. A native accessibility read can outlast the polling deadline.

Window image coordinates are valid only for the captured window and bounds. If the point is covered, use `computer_background` with an exact ID. Image-based mouse actions and batch steps check the target at dispatch, including both drag endpoints. Explicit `coordSpace: "screen"` uses the physical desktop. Overlapping X11 windows are treated as ambiguous. The desktop can still change after a check.

For repeated observations use `computer_ui_tree({ windowId: "12345", diff: true })`. The first call returns a full tree. Subsequent calls show added and removed lines, with changes represented as a removal and an addition. The session keeps eight complete snapshots keyed by window, filters and coordinate mapping. Truncated results reset the baseline. Accessible names and roles depend on the platform and app. macOS and X11 require the same dependencies as background control.

Tool errors end with a `Recovery` line holding a code and a hint, also available as `structuredContent.error`. Invalid arguments name the allowed range, values or fields. For example, `stale_ref` calls for another inspection, `stale_capture` for a new screenshot and `window_occluded` for background controls. Respect `policy_denied` and never automatically replay an action after a failure.
