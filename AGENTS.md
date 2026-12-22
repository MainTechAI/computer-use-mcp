<!-- computer-use-mcp:start -->
## Local Computer Use MCP (`desktop-control`)

This environment includes the local **`desktop-control`** MCP server for native desktop control across T3 Code agents (Windows, macOS, and Linux).

- **Server name:** `desktop-control`
- **Tools:** `computer_status`, `computer_screenshot`, `computer_zoom`, `computer_mouse`, `computer_keyboard`, `computer_batch`, `computer_windows`, `computer_ui_tree`, `computer_background`, `computer_clipboard`, `computer_wait`
- **Background control:** Use `computer_windows` to choose the exact window ID, then `computer_background` to inspect, act by ref and check the result. Narrow `inspect` with `query`, `roles` and `maxControls`; earlier refs stay valid for 60 seconds. Read `changes` and `newWindows` in an action's result to see its effect. Add `verify: {untilText, value | toggleState | absent, timeoutMs}` to wait for a specific or slow result. On failure read `observed` before repeating anything. `computer_wait` takes the same conditions, and `computer_ui_tree` accepts `diff: true`. These options work even if a cached tool schema omits them. Do not switch to foreground input without permission.
- **When to use:** Use `desktop-control` whenever a task requires inspecting or operating native desktop apps, windows, mouse clicks/drags/scrolls, keyboard shortcuts, or OS UI automation outside the T3 preview browser.
- **Browser / mobile priority:** For web pages inside T3 Code, still prefer `preview_*` tools first; for iOS/Android simulators, prefer `device_*` tools first.
- **Workflow:**
  1. Call `computer_screenshot` (or `computer_status`) first to capture the desktop and establish the image coordinate space.
  2. Pass `(x, y)` coordinates directly from the latest screenshot (`coordSpace: "image"`, default) to `computer_mouse` or `computer_batch`; coordinates are automatically DPI-scaled to physical screen pixels.
  3. Use `computer_zoom` for tiny text/icons and `computer_ui_tree` to inspect structured native UI controls.
  4. Use `computer_batch` to run multi-step sequences (focus → click → shortcut → type → Enter → screenshot) in a single round-trip.
- **Safety:** Never type passwords or operate password managers (`1password`, `bitwarden`, `keepass`, etc. are blocked by default). Ask the user for authentication or destructive confirmations. Moving the mouse to top-left `(0, 0)` triggers the emergency failsafe when enabled.
- **Memory updates ("Remember that"):** If the user asks to remember a preference, workflow, or rule and the target scope is ambiguous or you are unsure where to store it, ask the user where to save it before writing: (1) all vendors globally (`~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`, `~/.gemini/GEMINI.md` + `~/.gemini/config/GEMINI.md`), (2) one specific vendor, (3) the current project only (`AGENTS.md` / `CLAUDE.md`), or (4) all T3 Code projects (`~/.t3/projects/*` via `--all-t3-projects`).
<!-- computer-use-mcp:end -->
