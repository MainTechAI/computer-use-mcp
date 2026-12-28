# Reference

Everything the [README](../README.md) leaves out.

- [Tools](#tools)
- [Environment variables](#environment-variables)
- [Local models](#local-models)
- [Platform support](#platform-support)
- [AI input](#ai-input)
- [Background control](#background-control)
- [Activity widget](#activity-widget)
- [Waiting, coordinates and diffs](#waiting-coordinates-and-diffs)
- [Agent instructions and skill](#agent-instructions-and-skill)
- [Updating](#updating)
- [Troubleshooting](#troubleshooting)

## Tools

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

## Environment variables

| Variable | Default | Description |
| --- | --- | --- |
| `COMPUTER_USE_FAILSAFE_CORNER` | `false` | Set `true` to block all mouse/keyboard input whenever the mouse is at top-left `(<=2, <=2)` |
| `COMPUTER_USE_ALLOWED_APPS` | *(empty = all)* | Optional CSV allowlist of process names or window title substrings (e.g. `notepad,chrome,code`) |
| `COMPUTER_USE_BLOCKED_APPS` | `1password,bitwarden,keepass,dashlane,lastpass,credentialuibroker` | CSV blocklist of apps the agent may never focus or send input to |
| `COMPUTER_USE_MAX_WIDTH` | `1280` | Default maximum width of screenshots in pixels |
| `COMPUTER_USE_MAX_BATCH_STEPS` | `20` | Maximum actions permitted in a single `computer_batch` call (1–50) |
| `COMPUTER_USE_AGENT_CURSOR` | `true` | Windows only. Set `false` to hide the agent's own cursor during background control |
| `COMPUTER_USE_ACTIVITY_WIDGET` | `true` | Windows only. Set `false` to hide the [activity widget](#activity-widget) |
| `COMPUTER_USE_INPUT` | `system` | Set `driver` to send mouse and keyboard input through a driver you installed. See [AI input](#ai-input) |
| `COMPUTER_USE_TOOLS` | *(empty = all)* | CSV list of the tools to offer, with or without `computer_` in front (e.g. `windows,background`). See [Local models](#local-models) |
| `COMPUTER_USE_DRY_RUN` | `false` | Set `true` to validate and log input actions without injecting OS events |

## Local models

The server works with models you run yourself, for example in LM Studio or Ollama. The model has to support tool calls.

**Context length.** All eleven tools take about 4,700 tokens before the conversation starts. LM Studio, and Ollama on graphics cards with less than 24 GB of memory, load models with 4,096 tokens by default, so the request is rejected. There are two ways around that:

- Load the model with at least 16,384 tokens. In LM Studio that's the context length you choose when loading the model. In Ollama it's the slider in the app's settings, or `OLLAMA_CONTEXT_LENGTH=16384` when you run `ollama serve`. Apps with long instructions of their own, such as coding agents, need a lot more.
- Offer fewer tools. These two take about 1,000 tokens and are enough to list windows and to read, fill in and press controls in the background:

```json
"env": { "COMPUTER_USE_TOOLS": "windows,background" }
```

The server's instructions only mention the tools you offer. A misspelled tool name stops the server at startup and shows the valid ones.

**Models without vision.** Leave out `screenshot` and `zoom`. Without `computer_screenshot` the server sends no pictures after an action either.

**Small mistakes.** Small models often send `"100"` for a number, `null` for an option they skip or the name of a control in place of its ref. The server accepts these when only one reading is possible, and otherwise says what to correct. A control name has to match, ignoring case, exactly one control that supports the action, in a complete list.

On Windows, Gemma 4 E2B and E4B filled in and saved a small test form in the background with those two tools and Ollama's default 4,096 tokens. E2B did the same in LM Studio. LFM 2.5 2.6B got there in Ollama too, but pressed Save three times. Expect mistakes from models this small, and try them on something harmless first.

## Platform support

| OS | How desktop operations run | Prerequisites |
| --- | --- | --- |
| Windows 10/11 | Rust calls Win32 for status, windows, screenshots and zoom. Input, clipboard, accessibility and window changes use a persistent [PowerShell worker](../native/windows/worker.ps1), started on demand. | None beyond the build tools |
| macOS | Rust runs the [desktop](../native/macos/desktop.swift) and [accessibility](../native/macos/background.swift) Swift helpers, `screencapture`, `sips` and `osascript`. | Xcode command line tools. Accessibility and Screen Recording access. |
| Linux X11 | Rust runs `xdotool`, `wmctrl`, `scrot` and `xclip`, with a [Python AT-SPI helper](../native/linux/background.py) for accessibility. | Those tools, `python3-pyatspi`, and ImageMagick for scaled JPEG captures |
| Linux Wayland | Screenshots use `grim` and the clipboard uses `wl-clipboard`. Input needs `xdotool`. Accessibility is unsupported. | `grim`, `wl-clipboard` |

Requests run one at a time. A native call that times out fails the request. Inspect the result before repeating any action that might have taken effect. The server caps requests at 8 MiB and Windows output images at 32 million pixels. Window capture on Windows uses `PrintWindow`, so covered windows show their own contents. Linux captures the visible screen rectangle.

## AI input

Some software ignores the input that programs normally send, such as certain remote desktop and virtual machine clients, emulators and kiosk apps. AI input is for those. It gives the agent a virtual keyboard and mouse at driver level, which the system treats as devices. Leave this off unless you need it. It is slower, and it needs a driver that you install yourself.

| OS | Driver | Notes |
| --- | --- | --- |
| Windows 11 x64 | [AI Input](../native/windows/driver/README.md) | Our user-mode driver. Tested in a Windows 11 VM. The source build is unsigned. Windows 10 build 19041 and later is a build target, still untested on Windows 10. |
| Windows 10/11 x64 | [FakerInput](https://github.com/Ryochan7/FakerInput) 0.1.x | Older signed option. Its author archived it in December 2025. |
| Linux X11 | uinput, part of the kernel | Needs access to `/dev/uinput`. Wayland, Xvfb and VNC displays are not supported. |
| macOS | None | The available driver only takes commands from root. |

**Turn it on.** Install the driver, add `COMPUTER_USE_INPUT` to the server's environment in your client's MCP config, and restart the client. Agents cannot change this setting.

```json
"env": { "COMPUTER_USE_INPUT": "driver" }
```

`computer_status` then has an `input` entry with the name of the driver behind it, whether it is ready and the reason if not. To check without an agent, set the variable in a terminal and run `desktop-control --check`. If the driver is missing or fails, mouse and keyboard actions return an error. The server never switches back to normal input on its own.

**AI Input on Windows.** Use a signed release of `AI Input.msi` when available. Check the publisher and signature, open the MSI, and approve the administrator prompt. Close MCP clients before removing **AI Input** under **Settings → Apps**. Do not install an unsigned build or a test certificate on your PC. See [building and signing](../native/windows/driver/README.md) for the release requirements.

The server tries AI Input first. If it is installed but busy, disabled, broken or incompatible, the action fails. Only an absent AI Input device allows the server to try FakerInput. Restart your MCP client after changing drivers.

**FakerInput on Windows.** Create a restore point first. Download the MSI from the [FakerInput releases](https://github.com/Ryochan7/FakerInput/releases) and check that it is signed by Ryodigi Solutions LLC.

```powershell
Get-AuthenticodeSignature .\FakerInput_Setup_0.1.1_x64.msi | Format-List Status, SignerCertificate
```

Run it as administrator. Windows then asks whether to install software from Ryodigi Solutions LLC. Untick **Always trust software from** this publisher before you choose **Install**. It should not need a restart. To remove it, close your MCP clients and uninstall FakerInput under **Settings → Apps**. Don't delete its devices in Device Manager. One user who did [lost all keyboard and mouse input](https://github.com/Ryochan7/FakerInput/issues/1).

**Set up Linux.** Load the module and let the logged-in user open it:

```bash
sudo modprobe uinput
echo uinput | sudo tee /etc/modules-load.d/desktop-control.conf
echo 'KERNEL=="uinput", SUBSYSTEM=="misc", OPTIONS+="static_node=uinput", TAG+="uaccess"' | sudo tee /etc/udev/rules.d/60-desktop-control.rules
sudo udevadm control --reload
sudo udevadm trigger /dev/uinput
```

Log in on the computer itself, not over SSH: the rule only covers the person at the screen. If you choose your layout with `setxkbmap`, run it again once `computer_status` in your agent says the input is ready. The server connects its keyboard only then, and a new keyboard gets the system's default layout. `desktop-control --check` does not help here, because it uses a keyboard of its own.

To undo it, delete those two files and restart.

Other programs can also use these drivers. AI Input accepts one client at a time in the active local console session, at medium integrity or higher. That includes other ordinary programs you run. FakerInput has no such session restriction. The server's safety checks only apply to actions sent through the server.

**What is different**

- Typing works like a real keyboard, so only characters on the active layout are possible. Otherwise nothing is typed and the error suggests the clipboard. Caps Lock must be off, and nobody may hold Shift, Ctrl, Alt or Meta. Shortcuts such as Ctrl+C also work on layouts without Latin letters.
- F13 to F24 and media keys are not available. Scrolling moves in whole notches.
- If a mouse or keyboard action fails or is refused, everything the agent held down is released.
- The server moves the pointer in small steps and checks where it is. If it does not arrive, for example because a game or virtual machine has captured it, nothing is clicked. It can end one or two pixels off, mostly at high pointer speeds.
- Windows maps absolute HID mouse positions to the primary display. On other displays, including ones left of or above it, the server uses relative moves and checks the actual cursor position.
- AI Input releases keys and buttons when the server closes its handle or dies. Only FakerInput needs a second `desktop-control` process for this. Killing both processes can leave a key held until you press it.

The blocklist, allowlist, emergency corner, dry run and window checks work the same. On Windows the server also refuses to type, click or scroll in permission prompts, on the lock screen and in programs that run with higher privileges than it does, because a driver would otherwise reach them. It can still move the pointer over them, but not while it holds a mouse button. These refusals show up as failed steps in the [activity widget](#activity-widget).

This is for compatibility only. The virtual devices do not pretend to be real ones or hide that input is automated. On Linux they are called `AI input keyboard` and `AI input mouse`, followed by a number. Anti-cheat software may flag or block such drivers, and using them can break a game's rules.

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

On Windows, background actions show a yellow cursor labelled "agent" on the control they operate. It is separate from your pointer, ignores clicks and never takes focus. It sits directly above the target window and its open menus and dialogs, so other windows in front of that one cover it too. It follows the window and disappears after five seconds without an action, or when the agent captures the desktop. When the agent uses your real pointer instead, the same yellow cursor sits on it and goes away 1.5 seconds after the last mouse action. macOS and Linux do not show it yet.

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

## Activity widget

On Windows a small card in the bottom right corner of the main display shows what the agent is doing. It lists the last four steps with the app they happened in. Repeats of the same step share one line with a count. A yellow dot marks the running step, a green check a finished one and a red cross one that failed or a wait that timed out. A check on a background action means the app accepted it, even if a `verify` condition was not met. The card goes away ten seconds after the last step.

The card only shows things. Clicks go through it, it never takes focus, and the agent's own screenshots leave it out. If several agents work at once, their cards stack, and one agent's card can show up in another agent's screenshot of the whole display.

It shows the names of buttons and fields and the text the agent waits for, but not what the agent types, fills in or copies, only how much. Single character keys are not named either, unless they are part of a shortcut such as Ctrl+S. For a launched file or link it shows just the file name or the site. A request that the safety settings refuse does not appear, and neither do the actions of a dry run. macOS and Linux do not have the widget yet.

## Waiting, coordinates and diffs

For a transition, try `computer_wait({ untilText: "Save", ms: 3000, screenshotAfter: false })`. The wait uses an explicit `windowId`, then the last window capture, otherwise the foreground window. Only foreground polling aborts on a focus change. A closing screenshot refreshes the full target window so a following zoom stays on that window. Set `screenshotAfter: false` to preserve the exact previous mapping. A native accessibility read can outlast the polling deadline.

Window image coordinates are valid only for the captured window and bounds. If the point is covered, use `computer_background` with an exact ID. Image-based mouse actions and batch steps check the target at dispatch, including both drag endpoints. Explicit `coordSpace: "screen"` uses the physical desktop. Overlapping X11 windows are treated as ambiguous. The desktop can still change after a check.

For repeated observations use `computer_ui_tree({ windowId: "12345", diff: true })`. The first call returns a full tree. Subsequent calls show added and removed lines, with changes represented as a removal and an addition. The session keeps eight complete snapshots keyed by window, filters and coordinate mapping. Truncated results reset the baseline. Accessible names and roles depend on the platform and app. macOS and X11 require the same dependencies as background control.

## Agent instructions and skill

The server sends short usage instructions to every client when it connects. The optional installer also adds instructions and a skill to your agent config files. The skill keeps its existing `computer-use` directory so upgrades update it in place.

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

## Updating

Run the install command again with `--force`. Windows cannot replace a program while a client is running it, but it can rename it. You don't have to close anything:

```powershell
cd ~\.cargo\bin
Rename-Item desktop-control.exe "desktop-control-$(Get-Random).old.exe"
cargo install --locked --force --git https://github.com/MainTechAI/computer-use-mcp
```

Open sessions keep the old version and new ones use the update. Delete the `.old.exe` file once nothing uses it.

The executable contains its helper scripts and keeps a copy in your cache folder, such as `%LOCALAPPDATA%\desktop-control` on Windows. It writes that copy again if it is missing or changed.

## Troubleshooting

### A thread cannot see the desktop tools

Run `desktop-control --probe`. It requests native status without printing window titles. If this succeeds but an agent lacks tools, check that its provider has `desktop-control` enabled and reconnect the session. A local probe cannot inspect an existing provider session.

### Linux cannot open the display

Some clients start servers with a minimal environment. Add `DISPLAY`, and `XAUTHORITY` if you use it, to the server's `env` in the client config. On Wayland add `WAYLAND_DISPLAY` and `XDG_RUNTIME_DIR`.

### Upgrading from the Node version

Point the entry's command at the Rust executable, clear its arguments and keep its environment variables. Rename an old `computer-use` entry to `desktop-control`. If you installed agent instructions, rerun the installer with the same targets after rebuilding. Reconnect your agent session. The `computer_*` tool names stay the same.

### Tool errors

Tool errors end with a `Recovery` line holding a code and a hint, also available as `structuredContent.error`. Invalid arguments name the allowed range, values or fields. For example, `stale_ref` calls for another inspection, `stale_capture` for a new screenshot and `window_occluded` for background controls. Respect `policy_denied` and never automatically replay an action after a failure.
