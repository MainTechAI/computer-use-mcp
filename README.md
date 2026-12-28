<p align="center">
  <img src="assets/banner.svg" alt="Computer Use MCP for any AI agent. An agent clicks Save in one window while you type in another.">
</p>

<p align="center">
  <a href="https://github.com/MainTechAI/computer-use-mcp/actions/workflows/verify.yml"><img src="https://github.com/MainTechAI/computer-use-mcp/actions/workflows/verify.yml/badge.svg?branch=master" alt="Build status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-0f4f4c" alt="MIT license"></a>
  <a href="https://buymeacoffee.com/maintechai"><img src="https://img.shields.io/badge/Buy%20me%20a%20coffee-ffc940?logo=buymeacoffee&logoColor=black" alt="Buy me a coffee"></a>
</p>

AI agents are good with code and web pages, but most of them can't touch the other apps on your computer. This MCP server lets them. Your agent can look at the screen, click, type and manage windows, much like you would.

https://github.com/user-attachments/assets/0fc5ae5c-c1c7-4427-9e6c-f62b4981e9c3

<p align="center">
  <sub>A scripted demo, sped up. Every click and brush stroke is real input sent through this server, and the painting took about 16 minutes.</sub>
</p>

It can also work in the background. The agent uses one window while you keep your mouse and keyboard in another. On Windows it even gets its own cursor.

It works with Claude, Codex, Gemini, T3 Code and anything else that can run a local MCP server.

## See what it's doing

On Windows a small card in the corner of your screen lists the agent's last few steps and the app each one happened in. Clicks go right through it, and it goes away ten seconds after the last step. If several agents are at work, each gets its own card.

https://github.com/user-attachments/assets/c5d4b6b1-29fe-491a-a544-b943d8e47949

<p align="center">
  <sub>Claude Code tests an app, finds a bug, fixes it and checks again, recorded in real time. The app and its bug were made for this demo. The panel on the left shows the agent's actual messages.</sub>
</p>

The card leaves out what the agent types, fills in or copies. It does show the names of buttons and fields and any text the agent waits for, so keep that in mind when you share your screen. Don't want it? Set `COMPUTER_USE_ACTIVITY_WIDGET=false` in the server's environment. The [reference](docs/REFERENCE.md#activity-widget) has the details.

## Install

You'll need [Rust](https://rustup.rs). On macOS and Linux you'll also need [a few system tools](docs/REFERENCE.md#platform-support).

```bash
cargo install --locked --git https://github.com/MainTechAI/computer-use-mcp
desktop-control --check
```

If the check prints your display info, you're good. Now tell your agent about it.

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

**T3 Code**

Go to **Settings → Tools → Add MCP Server**. Name it `desktop-control` and enter the full path to the program as the command.

**LM Studio**

Open the **Program** tab on the right, click **Install → Edit mcp.json** and add the entry from `desktop-control --print-config`.

**Ollama**

Ollama runs the model, and the app you use it with runs the tools. Add the server to that app, for example Codex or Claude Code above.

Local models often start with too little memory for all the tools. If yours reports that the prompt is too long, see [local models](docs/REFERENCE.md#local-models).

**Claude Desktop and everything else**

Run `desktop-control --print-config` and paste the result into your app's MCP config. In Claude Desktop that's under **Settings → Developer → Edit Config**. Restart the app when you're done.

Then start a new chat and try something like:

> Open a text editor and write me a haiku about mice.

Please keep the name `desktop-control`. Claude Code already uses `computer-use` for its own server, and the two would clash.

## Good to know

Background mode needs an app that supports accessibility tools. Many do. A few still pop to the front, like Chrome and Electron apps when the agent types into a field. On Linux it needs X11, and Wayland support is [limited](docs/REFERENCE.md#platform-support) overall.

For everything else the agent uses your real mouse and keyboard, so you'll see your pointer move.

A few programs ignore that kind of input, such as some remote desktop and virtual machine apps. For those you can turn on [AI input](docs/REFERENCE.md#ai-input), a virtual keyboard and mouse at driver level. It's off by default and needs a driver you install yourself.

## Staying safe

You're giving an agent real control of your computer, so keep an eye on it. The server runs on your machine, but whatever the agent looks at, screenshots included, goes to the AI service you use. With a local model it stays on your computer, as long as the app you use it with doesn't send it anywhere.

Password managers are blocked out of the box. You can tighten things further with these settings in the server's environment:

- `COMPUTER_USE_FAILSAFE_CORNER=true` stops input while your mouse is in the top-left corner.
- `COMPUTER_USE_ALLOWED_APPS=notepad,code` limits the agent to the apps you list.
- `COMPUTER_USE_DRY_RUN=true` lets you test without anything actually being clicked or typed.

## Working on the code

It's written in Rust and lives in the `rust` folder:

```bash
cd rust
cargo test --locked --release
```

These tests use a pretend desktop, so they won't touch yours. CI also runs `cargo fmt --check` and `cargo clippy --locked --release --all-targets -- -D warnings`. The tests that use your real desktop are described at the top of the files in [rust/tests](rust/tests).

## More

The [reference](docs/REFERENCE.md) covers every tool and setting, [updating](docs/REFERENCE.md#updating) and troubleshooting. There are also notes on [how it works](docs/RESEARCH_AND_ARCHITECTURE.md) and on [T3 Code](docs/T3_CODE_INTEGRATION.md).

Something broken or missing? [Open an issue](https://github.com/MainTechAI/computer-use-mcp/issues).

[MIT](LICENSE) licensed.
