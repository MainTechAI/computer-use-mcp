---
name: computer-use
description: >-
  Native desktop mouse, keyboard, screenshot, zoom, window, clipboard, and UI Automation control
  through the local desktop-control MCP server. Use when a task requires
  seeing or operating native desktop applications on Windows, macOS, or Linux.
---

# Computer Use (`desktop-control` MCP Server)

Use the local **`desktop-control`** MCP server to inspect and control native desktop apps on this machine.

> Prefer dedicated browser and mobile simulator tools when you have them (`preview_*` and `device_*` in T3 Code) unless the user asks to control a native desktop browser or desktop app directly.

## Available Tools

| Tool | Purpose |
| --- | --- |
| `computer_status` | Inspect displays, DPI scale factors, virtual desktop bounds, cursor position, active window, permissions, and safety policy |
| `computer_screenshot` | Capture primary display, specific display, all displays, or a window with cursor crosshair and image-to-screen mapping |
| `computer_zoom` | Crop `[x1, y1, x2, y2]` at 1:1 native PNG resolution and re-anchor coordinates to the zoomed region |
| `computer_mouse` | `move`, `click`/`left_click`, `right_click`, `middle_click`, `double_click`, `triple_click`, `down`, `up`, `drag`, `scroll` |
| `computer_keyboard` | Unicode `type`, key/chord `press` (e.g. `ctrl+shift+p`, `alt+tab`, `win+r`), `down`, `up`, `hold` |
| `computer_batch` | Run up to 20 sequential actions (`focus_window`, `move`, `click`, `drag`, `scroll`, `type`, `press`, `wait`) + closing screenshot |
| `computer_windows` | `list`, `active`, `focus`, `minimize`, `maximize`, `restore`, `resize`, `close`, `launch` |
| `computer_ui_tree` | Inspect native UI Automation / accessibility controls with `@screen` and `@img` click centers (password fields redacted) |
| `computer_background` | Inspect a specific window and use a returned ref to invoke, toggle, select or replace a value without global input |
| `computer_clipboard` | `get` / `set` system clipboard plain text |
| `computer_wait` | Wait 50–10000ms or for untilText in windowId, the last captured window or the foreground |

## Recommended Loop

1. Call `computer_screenshot` (or `computer_status`) to observe the screen and set the active image coordinate space.
   For background tasks, list windows and use `computer_background` with an exact window ID and `inspect`. Use only listed actions. Ask before switching to foreground input. Each line is `ref role "name" = "value" [actions]`. Refs last 60 seconds and survive further inspections. Page with the offset from the More line. Each action returns changes (- before, + after) and newWindows. To wait for a specific or slow result, use verify.untilText to match a control by name. Add value for exact text, toggleState for On, Off or Indeterminate, or absent: true for disappearance. The same conditions work on computer_wait. A failed check returns observed, the current state of the closest matching control, or null if none has that name. Never repeat a dispatched action on timeout without checking its effects.
2. Target UI elements using coordinates directly from the screenshot (`coordSpace: "image"` is default) or inspect exact control centers with `computer_ui_tree`.
   Use diff=true for repeated tree reads. If a window image is stale or covered, refresh the screenshot or inspect background controls. Errors end with a Recovery line.
3. For tiny labels or dense controls, call `computer_zoom` first, then click inside the zoomed PNG.
4. Combine multi-step sequences (e.g. `focus_window` → `click` → `ctrl+a` → `type` → `Enter`) into `computer_batch` for speed.
5. Verify the outcome using the returned closing screenshot before continuing.

If `computer_status` has an `input` entry, the user turned on AI input, a virtual keyboard and mouse at driver level. Typing is then limited to the active keyboard layout, so paste other text with `computer_clipboard`. If `ready` is false, tell the user. Never install or change a driver yourself.

## Safety Rules

- Never enter credentials, 2FA codes, or interact with password managers — ask the user to complete authentication.
- Confirm with the user before destructive actions, purchases, sending messages, or changing OS security settings.
- If `COMPUTER_USE_FAILSAFE_CORNER=true`, moving the physical mouse to top-left `(0, 0)` immediately halts input.

## Cross-Vendor Memory Updates

- When the user says *"Remember that..."* or asks to persist a rule/preference and the destination isn't explicit (or you are unsure where to write it), ask the user to choose:
  1. **All vendors globally** (`~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`, `~/.gemini/GEMINI.md` & `~/.gemini/config/GEMINI.md`)
  2. **A specific vendor only** (Claude, Codex, or Antigravity)
  3. **This project only** (`AGENTS.md` / `CLAUDE.md` in the repository root)
  4. **All T3 Code projects** (`~/.t3/projects/*`, which can be synced with `--all-t3-projects`)
