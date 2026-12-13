# Research & Architecture Notes

## 1. Landscape Research Summary

### Claude Code Built-in Computer Use (`computer-use` MCP)
- Claude Code exposes an off-by-default built-in `computer-use` MCP server using a **vision-action loop**:
  - `screenshot` + `zoom` (high-res crop of dense UI regions)
  - Mouse controls (`mouse_move`, `left_click`, `right_click`, `double_click`, `triple_click`, `middle_click`, `left_click_drag`, `scroll`)
  - Keyboard controls (`type`, `key`, modifier holds)
- **Limitation**: Claude Code's built-in `computer-use` is **macOS-only** and tied to Claude's native harness.

### T3 Code (`pingdotgg/t3code`) Current State
- **`main` branch**:
  - Has **Browser Preview** (`preview_*`), **Mobile Devices** (`device_*`), and **SnapShots** (user-triggered hotkey window capture, read-only).
  - Has an extensible **MCP Tools** system (`apps/server/src/mcp/`, `~/.t3/userdata/settings.json`, `t3_mcp_server_update`, and Labs MCP Gateway) that injects user-configured local stdio MCP servers into **Claude, Codex, Antigravity, OpenCode, Grok Build, and Kiro**.
  - Does **not** ship built-in native desktop computer use on `main`.
- **Open PR [#51076](https://github.com/pingdotgg/t3code/pull/51076)** (*"feat: agents can drive macOS apps in the background"*):
  - Adds four internal `computer_*` tools (`computer_status`, `computer_snapshot`, `computer_action`, `computer_open`) backed by macOS Accessibility (`@crowecawcaw/xa11y`) + background window event posting.
  - Still open/unmerged and **macOS-only** (Windows & Linux drivers are future work).
  - Follow-up bugs (#52675, #52676) highlighted two crucial engineering lessons:
    1. Avoid per-step activation/deactivation delays during batched actions.
    2. Ensure graceful worker teardown on cancel/close.

### Best Practices for Reliable Computer Use MCP Servers
1. **Dynamic Image ↔ Screen Coordinate Mapping**:
   - Vision models operate best on screenshots capped around `1280×720`–`1366×768` (JPEG q85 for fast transport + low token usage, PNG for zoomed close-ups).
   - Never ask the model to do manual DPI math: track the exact `CaptureMapping` (`originX`, `originY`, `scaleX`, `scaleY`, `imageWidth`, `imageHeight`) server-side and map `(x, y)` from image space into physical pixels automatically.
2. **Per-Monitor DPI v2 Awareness on Windows**:
   - Without `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)`, Windows laptops at 125%/150%/175% display scaling suffer severe click offsets because GDI capture, window rects, and `SendInput` disagree on logical vs. physical pixels.
3. **Strict Content Ordering (`text` → `image`)**:
   - Return structured metadata text (capture dimensions, scale, cursor position, active window) *before* the base64 image block in MCP tool responses.
4. **Zero Native C++ Compilation Dependencies**:
   - Libraries like `robotjs` or `nut-js` frequently break on Windows/Node 22 due to `node-gyp` / MSVC / ABI mismatches.
   - A persistent **PowerShell/.NET C# in-memory worker** (`Add-Type` once at startup, then NDJSON-over-stdio) compiles in ~500ms once and executes native Win32 `SendInput`, GDI+ `CopyFromScreen`, DWM bounds, Clipboard, and `UIAutomationClient` calls in **5–30ms** with zero external dependencies on every Windows 10/11 PC.
5. **Defense-in-Depth Safety**:
   - Redact `IsPassword` fields in accessibility snapshots.
   - Block password manager windows by default (`1password`, `bitwarden`, `keepass`, `dashlane`, `lastpass`, `credentialuibroker`).
   - Support an emergency **failsafe corner** (`(0,0)`), explicit app allowlists, and `dryRun` verification mode.

---

## 2. System Architecture

```mermaid
flowchart LR
    T3["T3 Code (Claude / Codex / Antigravity / OpenCode / Kiro)"]
    MCP["computer-use-mcp-t3-code (Node.js MCP stdio server)"]
    MAP["Coordinate Mapper + Key Parser + Safety Policy"]
    WIN["Windows Driver (Persistent NDJSON Win32 + GDI+ + UIA Worker)"]
    MAC["macOS Driver (CoreGraphics + screencapture + sips + osascript)"]
    LIN["Linux Driver (xdotool / scrot / grim / wmctrl / xclip)"]

    T3 <-->|"MCP stdio (JSON-RPC)"| MCP
    MCP --> MAP
    MAP --> WIN
    MAP --> MAC
    MAP --> LIN
```
