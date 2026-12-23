<p align="center">
  <img src="assets/banner.svg" alt="Computer Use MCP for T3 Code. An agent clicks Save in one window while you type in another.">
</p>

<p align="center">
  <a href="https://github.com/MainTechAI/computer-use-mcp-t3-code/actions/workflows/verify.yml"><img src="https://github.com/MainTechAI/computer-use-mcp-t3-code/actions/workflows/verify.yml/badge.svg?branch=master" alt="Build status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-0f4f4c" alt="MIT license"></a>
  <a href="https://buymeacoffee.com/maintechai"><img src="https://img.shields.io/badge/Buy%20me%20a%20coffee-ffc940?logo=buymeacoffee&logoColor=black" alt="Buy me a coffee"></a>
</p>

T3 Code can drive a browser and a phone simulator, but not the rest of your desktop. This MCP server adds that. Claude, Codex, Antigravity and the other agents in [T3 Code](https://github.com/pingdotgg/t3code) can take screenshots, click, type and manage windows in your native apps.

Agents can also work in a background window through its accessibility controls, so your mouse and keyboard stay yours.

The server is written in Rust and runs on your own machine.

## Install

You need [Rust](https://rustup.rs). macOS and Linux also need a few [system tools](docs/REFERENCE.md#platform-support).

```bash
git clone https://github.com/MainTechAI/computer-use-mcp-t3-code.git
cd computer-use-mcp-t3-code
cargo build --manifest-path rust/Cargo.toml --release --locked
rust/target/release/desktop-control --check
```

Then in T3 Code, open **Settings → Tools → Add MCP Server** and enter:

- **Name:** `desktop-control`
- **Command:** the full path to `rust/target/release/desktop-control` (add `.exe` on Windows)

Start a new thread and try:

> Open a text editor and write me a haiku about mice.

Keep the cloned folder, because the server loads helper scripts from it. If you'd rather edit `settings.json`, `desktop-control --print-t3-config` prints the entry to paste.

Optionally, `desktop-control --install-agent-docs` [adds usage instructions](docs/REFERENCE.md#agent-instructions-and-skill) to your Claude, Codex and Antigravity config.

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
