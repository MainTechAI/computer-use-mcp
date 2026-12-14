<!-- computer-use-mcp:start -->
## Local Computer Use MCP (`computer-use`)

This environment includes the local **`computer-use`** MCP server for native desktop control across T3 Code agents (Windows, macOS, and Linux).

- **Server name:** `computer-use`
- **Tools:** `computer_status`, `computer_screenshot`, `computer_zoom`, `computer_mouse`, `computer_keyboard`, `computer_batch`, `computer_windows`, `computer_ui_tree`, `computer_clipboard`, `computer_wait`
- **When to use:** Use `computer-use` whenever a task requires inspecting or operating native desktop apps, windows, mouse clicks/drags/scrolls, keyboard shortcuts, or OS UI automation outside the T3 preview browser.
- **Browser / mobile priority:** For web pages inside T3 Code, still prefer `preview_*` tools first; for iOS/Android simulators, prefer `device_*` tools first.
- **Workflow:**
  1. Call `computer_screenshot` (or `computer_status`) first to capture the desktop and establish the image coordinate space.
  2. Pass `(x, y)` coordinates directly from the latest screenshot (`coordSpace: "image"`, default) to `computer_mouse` or `computer_batch`; coordinates are automatically DPI-scaled to physical screen pixels.
  3. Use `computer_zoom` for tiny text/icons and `computer_ui_tree` to inspect structured native UI controls.
  4. Use `computer_batch` to run multi-step sequences (focus → click → shortcut → type → Enter → screenshot) in a single round-trip.
- **Safety:** Never type passwords or operate password managers (`1password`, `bitwarden`, `keepass`, etc. are blocked by default). Ask the user for authentication or destructive confirmations. Moving the mouse to top-left `(0, 0)` triggers the emergency failsafe when enabled.
<!-- computer-use-mcp:end -->
