# T3 Code Integration & Upstream PR Blueprint

This guide covers:
1. **Installing & testing** `computer-use-mcp-t3-code` inside your local **T3 Code** app today.
2. **How T3 Code loads local MCP servers** across every provider.
3. **Upstream PR blueprint** for bringing native Windows/Linux computer use into [`pingdotgg/t3code`](https://github.com/pingdotgg/t3code) alongside PR [#51076](https://github.com/pingdotgg/t3code/pull/51076).

---

## 1. Installing in T3 Code Today

T3 Code supports local stdio MCP servers natively via `~/.t3/userdata/settings.json` (documented in `pingdotgg/t3code/docs/user/tools.md`) and distributes them automatically to **Claude, Codex, Grok Build, OpenCode, and ACP agents (including Antigravity and Kiro)**.

### Build & Verify Locally
```bash
cargo build --manifest-path rust/Cargo.toml --release --locked
rust/target/release/desktop-control --check
```

Verify that the output shows `"dpiAware": true`, your display count and a capture mapping.

### Register in T3 Code

Use `desktop-control` as the server name. If you registered this project as `computer-use`, [update the existing registration](REFERENCE.md#upgrading-from-the-node-version) to avoid a name conflict in Claude Code.

1. In **Settings → Tools → Add MCP Server**, enter the name `desktop-control`, the command `<repo>/rust/target/release/desktop-control` (`.exe` on Windows) and no arguments.
2. Ask a T3 Code agent to register `desktop-control` with `t3_mcp_server_update` for the environment or a single `projectId`.
3. Run `desktop-control --print-t3-config` to generate the `desktop-control` entry for `mcpServers`.

> **Important:** T3 Code reads `settings.json` immediately on save, and **new agent sessions** receive the MCP server when they start. Start a fresh thread after adding it to test live!

### Recommended Test Prompt in a New Thread

Once registered, open a new T3 Code thread and try:
1. *"Call `computer_status` and tell me my screen resolution, cursor coordinates, and active window."*
2. *"Take a `computer_screenshot` and describe what you see."*
3. *"Launch Notepad with `computer_windows`, focus it, click inside it, and type 'Hello from T3 Code Computer Use!' using `computer_batch`."*

### Sync Global Instructions & Skills Across Providers

To install instructions for the `desktop-control` MCP server across **Claude Code**, **Codex**, and **Antigravity**, run the following command.

```bash
rust/target/release/desktop-control --install-agent-docs
```

This idempotently updates (preserving any existing user rules via `<!-- computer-use-mcp:start/end -->` markers):
- **Claude Code:** `~/.claude/CLAUDE.md` and `~/.claude/skills/computer-use/SKILL.md`
- **Codex:** `~/.codex/AGENTS.md` and `~/.codex/skills/computer-use/SKILL.md`
- **Antigravity:** `~/.gemini/GEMINI.md`, `~/.gemini/config/GEMINI.md`, and `~/.gemini/config/skills/computer-use/SKILL.md`

Pass `--targets=all --project-dir=<path>` to also install per-project `AGENTS.md`, `CLAUDE.md`, and `.agents/skills/computer-use/SKILL.md`, or `--uninstall-agent-docs` to remove cleanly.

---

## 2. Platform Notes & Permissions

### Windows 10 / 11
- **No extra OS privacy toggles required** for standard user apps.
- Uses **Per-Monitor DPI Awareness v2** (`SetProcessDpiAwarenessContext`), Win32 `SendInput`, GDI and `PrintWindow` captures, DWM extended window bounds, and **Windows UI Automation**.
- **UIPI / Elevated Windows**: Windows blocks non-elevated processes from sending input to Administrator windows (e.g., elevated Terminal, Task Manager, UAC prompts). This is an OS security boundary.

### macOS
- Grant **Accessibility** and **Screen Recording** permissions to T3 Code (or the terminal launching `t3`) in **System Settings → Privacy & Security**.
- `computer_status` automatically reports whether `AXIsProcessTrusted()` and `CGPreflightScreenCaptureAccess()` are granted.

### Linux
- **X11**: Install `xdotool`, `scrot` (or `imagemagick`), `wmctrl`, and `xclip`.
- **Wayland**: Install `grim` and `wl-clipboard` (and `ydotool`/`wtype` for input).

---

## 3. Upstream PR Blueprint for `pingdotgg/t3code`

Researching `pingdotgg/t3code` shows that open PR [#51076](https://github.com/pingdotgg/t3code/pull/51076) (*"feat: agents can drive macOS apps in the background"*) introduces T3 Code's built-in `computer_*` toolkit (`apps/server/src/mcp/toolkits/computer/`) with a **macOS-only** driver (`apps/server/src/computerUse/macNative.ts`) and explicitly notes:

> *"a Linux/Windows driver can be added alongside the macOS one."*

### How This Repo Maps Cleanly to an Upstream `pingdotgg/t3code` PR

The upstream app is written in TypeScript, so everything except the worker script would be a port.

| Component in This Repo | Upstream Location in `pingdotgg/t3code` | Notes |
| --- | --- | --- |
| `native/windows/worker.ps1` | `apps/server/src/computerUse/winNativeWorker.ps1` (or compiled C# helper) | Killable persistent stdio worker matching `Driver.ts` lifecycle in PR #51076 |
| `rust/src/windows.rs`, `rust/src/driver.rs` | `apps/server/src/computerUse/winNative.ts` | Implements T3 Code's `Driver` protocol (snapshots, UIA tree, `SendInput`, window capture) |
| `rust/src/geometry.rs` | `apps/server/src/computerUse/coordinates.ts` | Pure Per-Monitor DPI v2 + virtual desktop coordinate mapper |
| `rust/keys.json`, `rust/src/server/input.rs` | `apps/server/src/computerUse/keys.ts` | Cross-platform key chord normalization mapped to Win32 `VK_*` + `KEYEVENTF_EXTENDEDKEY` |
| `rust/src/policy.rs` | Integrated with T3 Code's `ComputerUseSettings` (`allowAllApps`, `allowedApps`, `screenCaptureEnabled`) | Password redaction (`IsPassword`) and sensitive app protection |

### Key Lessons Incorporated from T3 Code Issues (#52675, #52676)
- **Batch execution without per-step focus thrashing** (addresses #52675): `computer_batch` executes multi-step pointer/keyboard sequences continuously with a single `focus_window` step instead of re-activating on every click.
- **Clean worker shutdown**: The worker belongs to one MCP session and ends with it. A worker that times out is discarded and its request is never replayed.
- **DPI & multi-monitor correctness**: Negative virtual-screen origins (e.g. a monitor left of primary) and fractional scaling (`125%`, `150%`, `175%`) are handled natively via `MOUSEEVENTF_VIRTUALDESK` + Per-Monitor DPI v2.

---

## 4. Proposed T3 Code Feature: Cross-Vendor Agent Memory ("Remember That")

Because T3 Code orchestrates multiple agent vendors (**Claude, Codex, Antigravity, OpenCode, Grok Build, Kiro**) that each maintain separate memory files (`~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`, `~/.gemini/GEMINI.md`), saying *"Remember that..."* in one thread currently only persists inside that vendor (or not at all).

### Proposed Architecture for `pingdotgg/t3code`
1. **Shared Memory Store (`~/.t3/userdata/memory.json` + project override)**:
   - Stores concise global and per-project user memories (`id`, `scope: "global" | "project"`, `text`, `createdAt`, `sourceThreadId`).
2. **Built-in T3 MCP Tools (`t3_memory_save`, `t3_memory_list`, `t3_memory_delete`)**:
   - Exposed through T3 Code's own `t3-code` MCP server so when a user says *"Remember that..."* in any thread on any provider, the agent calls `t3_memory_save`.
   - **Clarify destination when unsure:** Whenever the scope/destination isn't obvious (e.g. could apply globally across all projects vs. only the current repo, or whether to also mirror into external vendor CLI files), the agent asks the user where to save the memory:
     1. **Global T3 memory (all vendors & projects)**
     2. **Current project only** (`project` scope / repo `AGENTS.md` & `CLAUDE.md`)
     3. **Specific vendor(s) or external CLI sync** (`~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`, `~/.gemini/GEMINI.md`)
3. **Automatic Injection & Optional File Sync**:
   - T3 Code injects active global + project memories into `<t3_code_instructions>` at session start for **every** provider automatically.
   - Optionally mirrors a managed block (`<!-- t3-code-memory:start/end -->`, using the same idempotent upsert pattern implemented in `rust/src/agent_docs.rs`) to `~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`, and `~/.gemini/GEMINI.md` so standalone CLIs stay in sync too.
4. **Settings UI (`Settings → Memory`)**:
   - View, edit, toggle, or delete saved memories per project or globally.
