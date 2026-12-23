<p align="center">
  <img src="assets/banner.svg" alt="Computer Use MCP for any AI agent. An agent clicks Save in one window while you type in another.">
</p>

<p align="center">
  <a href="https://github.com/MainTechAI/computer-use-mcp-t3-code/actions/workflows/verify.yml"><img src="https://github.com/MainTechAI/computer-use-mcp-t3-code/actions/workflows/verify.yml/badge.svg?branch=master" alt="Build status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-0f4f4c" alt="MIT license"></a>
  <a href="https://buymeacoffee.com/maintechai"><img src="https://img.shields.io/badge/Buy%20me%20a%20coffee-ffc940?logo=buymeacoffee&logoColor=black" alt="Buy me a coffee"></a>
</p>

An MCP server that lets AI agents use your desktop. They can take screenshots, click, type and manage windows in your native apps. It works with Claude, Codex, Gemini, T3 Code and any other client that runs local MCP servers.

Agents can also work in a background window through its accessibility controls, so your mouse and keyboard stay yours.

The server is written in Rust and runs on your own machine.

## Install

You need [Rust](https://rustup.rs). macOS and Linux also need a few [system tools](docs/REFERENCE.md#platform-support).

```bash
cargo install --locked --git https://github.com/MainTechAI/computer-use-mcp-t3-code
desktop-control --check
```

Then add it to your client:

**Claude Code**

```bash
claude mcp add --scope user desktop-control -- desktop-control
```

**Codex**

```bash
codex mcp add desktop-control -- desktop-control
```

**Gemini CLI**

```bash
gemini mcp add --scope user desktop-control desktop-control
```

**T3 Code:** open **Settings → Tools → Add MCP Server**. Use `desktop-control` as the name and the full path to the program as the command.

**Claude Desktop and others:** run `desktop-control --print-config` and paste the result into the client's MCP config. In Claude Desktop that's **Settings → Developer → Edit Config**. Quit and reopen it afterwards.

Keep the name `desktop-control`, because Claude Code reserves `computer-use` for its own server. Start a new session and try:

> Open a text editor and write me a haiku about mice.

To update, see [Updating](docs/REFERENCE.md#updating).

## What agents can do

- **See:** Screenshot a display or window, zoom into small text, read the accessibility tree
- **Act:** Click, drag, scroll, type, press shortcuts, use the clipboard
- **Manage windows:** List, launch, focus, resize and close them
- **Work in the background:** Press buttons and fill in fields without moving your pointer
- **Go faster:** Run up to 20 steps in one call, or wait until something appears

On Windows you can watch it work. A labelled cursor of its own glides to each control the agent uses in the background, and yours stays where it is:

<img src="assets/agent-cursor.gif" width="446" alt="A yellow cursor labelled agent fills in a field, ticks two checkboxes and clicks Save.">

Coordinates are scaled for you, including on high-DPI and multi-monitor setups. All 11 tools are described in the [reference](docs/REFERENCE.md#tools).

Background control works on Windows, macOS and Linux with X11, for apps that expose accessible controls. Some apps still come to the front: Chromium and Electron do when a field is edited. Wayland support is [limited](docs/REFERENCE.md#platform-support).

## Safety

This gives an agent real control of your computer, so keep an eye on it.

- Password managers are blocked by default, and password fields are redacted from the accessibility tree.
- `COMPUTER_USE_FAILSAFE_CORNER=true` blocks input while your mouse is in the top-left corner.
- `COMPUTER_USE_ALLOWED_APPS=notepad,code` limits the agent to the apps you list.
- `COMPUTER_USE_DRY_RUN=true` checks actions without performing them.

Set these in the server's environment. The rest are in the [reference](docs/REFERENCE.md#environment-variables).

## Development

```bash
cd rust
cargo fmt --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release
```

The tests use a simulated desktop. To check a real one, run `cargo test --release --test stdio -- --ignored`, which only reads the screen. On Windows, `cargo test --release --test background -- --ignored --nocapture` also operates test windows, so leave the mouse alone while it runs.

[tools.json](rust/tools.json) defines the tools and [keys.json](rust/keys.json) the key names.

## More

- [Reference](docs/REFERENCE.md): tools, settings, background control and troubleshooting
- [T3 Code integration](docs/T3_CODE_INTEGRATION.md): setup details and the upstream plan
- [Research and architecture](docs/RESEARCH_AND_ARCHITECTURE.md): how it works and why

[MIT](LICENSE) licensed.
