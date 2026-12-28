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
4. **No Node Native Addons**:
   - Libraries like `robotjs` or `nut-js` frequently break on Windows/Node 22 due to `node-gyp` / MSVC / ABI mismatches.
   - A persistent **PowerShell/.NET C# in-memory worker** (`Add-Type` once at startup, then NDJSON-over-stdio) compiles in ~500ms once and executes native Win32 `SendInput`, Clipboard, and `UIAutomationClient` calls in **5–30ms** with zero external dependencies on every Windows 10/11 PC.
5. **Defense-in-Depth Safety**:
   - Redact `IsPassword` fields in accessibility snapshots.
   - Block password manager windows by default (`1password`, `bitwarden`, `keepass`, `dashlane`, `lastpass`, `credentialuibroker`).
   - Support an emergency **failsafe corner** (`(0,0)`), explicit app allowlists, and `dryRun` verification mode.

### AI input (driver level)
Compared in December 2026 for the optional `COMPUTER_USE_INPUT=driver` mode. The server never bundles or downloads a driver.

| Option | Decision |
| --- | --- |
| [AI Input](../native/windows/driver/README.md) (Windows) | **Preferred when installed.** Our UMDF 2 driver owns one client handle and releases held input on cleanup. A public release still needs signing. |
| [FakerInput](https://github.com/Ryochan7/FakerInput) (Windows) | **Used only when AI Input is absent.** MIT, user mode (UMDF), with its own device IDs. Version 0.1.1 has a valid, timestamped signature. Archived after that release. |
| [Interception](https://github.com/oblitum/Interception) (Windows) | Rejected. Last release in 2017, non-commercial terms for the driver, needs a restart, and it filters the user's real keyboard and mouse. Windows now [stops trusting](https://support.microsoft.com/en-US/Windows/Hardware/Drivers/the-windows-driver-policy) old kernel drivers that Microsoft did not sign. |
| [libvirtualhid](https://github.com/LizardByte/libvirtualhid) (Windows) | Rejected. Well maintained, but its Windows driver needs a paid licence and is not open source. Absolute positions still use the normal API. |
| [HIDMaestro](https://github.com/hifihedgehog/HIDMaestro) (Windows) | Rejected. It copies the identity of real devices and adds its own root certificate to the computer. |
| [uinput](https://docs.kernel.org/input/uinput.html) (Linux) | **Used on X11.** Part of the kernel, which removes the devices when the server ends. On Wayland the server cannot tell which window gets the input, so its app checks would not hold. |
| [Karabiner's virtual HID device](https://github.com/pqrs-org/Karabiner-DriverKit-VirtualHIDDevice) (macOS) | Rejected. Maintained, signed and public domain, but it only accepts root processes. An agent's input server should not run as root. |

Microsoft's [VHF overview](https://learn.microsoft.com/en-us/windows-hardware/drivers/hid/virtual-hid-framework--vhf-) still describes kernel mode only. The [VHF_CONFIG reference](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/vhf/ns-vhf-_vhf_config) documents the UMDF file handle, and the WDK ships `VhfUm.lib`. This works in the Windows 11 VM. A [HID minidriver](https://learn.microsoft.com/en-us/windows-hardware/drivers/hid/minidriver-operations) like vhidmini2 would leave client opens and closes to HIDClass. With VHF the driver owns its control interface and can release input on file cleanup.

We tested absolute HID reports with a second display on either side. [Windows maps them to the primary display](https://learn.microsoft.com/en-us/windows/win32/gdi/multiple-monitor-applications-on-different-systems). Both Windows drivers use relative reports and cursor feedback elsewhere. There is no switch to the normal input API.

---

## 2. System Architecture

```mermaid
flowchart LR
    T3["T3 Code (Claude / Codex / Antigravity / OpenCode / Kiro)"]
    MCP["desktop-control (Rust MCP stdio server)"]
    MAP["Coordinate Mapper + Key Parser + Safety Policy"]
    WIN["Windows Driver (Win32 in Rust + persistent NDJSON input and UIA worker)"]
    MAC["macOS Driver (Swift CoreGraphics and AX helpers + screencapture + sips + osascript)"]
    LIN["Linux Driver (xdotool / scrot / grim / wmctrl / xclip / AT-SPI helper)"]

    T3 <-->|"MCP stdio (JSON-RPC)"| MCP
    MCP --> MAP
    MAP --> WIN
    MAP --> MAC
    MAP --> LIN
```
