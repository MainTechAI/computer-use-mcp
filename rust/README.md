# Rust desktop-control server

This optional stdio MCP server exposes all 11 tools from the [TypeScript server](../README.md). Rust handles request validation, safety checks, coordinate mapping, batches, waits, and the 60-second background control references. Requests run one at a time so a single session has one current screenshot and independent background inspections for up to 16 windows.

## Build and try it

Use a recent stable Rust toolchain with the native linker for your OS. Run these commands from the **repository root**. On macOS and Linux, first install the [platform prerequisites](../README.md) and build the shared drivers with `npm ci` and `npm run build`.

```sh
cargo build --manifest-path rust/Cargo.toml --release --locked
rust/target/release/desktop-control --probe
rust/target/release/desktop-control --check
rust/target/release/desktop-control --print-t3-config
```

On Windows the executable is `rust\target\release\desktop-control.exe`. Run with no arguments to serve MCP over stdin and stdout. `--probe` prints a desktop summary. `--check` also captures a small screenshot in memory and checks the Windows worker on Windows. Both require desktop access.

`--print-t3-config` prints an example registration and leaves settings untouched. Use the printed command and empty argument array for **desktop-control** to opt in. Keep any existing app restrictions. To switch back, restore the previous Node command and arguments. The repository's npm CLI still handles agent instruction installation.

Build inside a trusted checkout. The binary looks for its helpers relative to `rust/target/release/`. If you move it or use a custom Cargo target directory, set `DESKTOP_CONTROL_REPO` to the absolute path of the trusted repository root in the server environment.

## Platform support

| OS | How desktop operations run |
| --- | --- |
| Windows 10/11 | Rust calls Win32 directly for status, displays, cursor, active window, window listing, screenshots and zoom. GDI scales into a top-down bitmap. Rust encodes JPEG or PNG. Input, clipboard, accessibility and window changes use the repository's [PowerShell worker](../native/windows/worker.ps1), started on demand and reused. No Node runtime is needed to serve MCP on Windows. |
| macOS and Linux | A persistent [Node adapter](scripts/driver.mjs) calls the repository's existing platform drivers. Node and the compiled `dist/` directory are required. The same accessibility and desktop session limitations apply, including limited UI tree support. |

The first worker call includes worker startup. A worker timeout ends that worker and fails the request. Inspect the result before repeating any action that might have taken effect. The server caps requests at 8 MiB and Windows output images at 32 million pixels. Window capture on Windows uses `PrintWindow` so occluded windows capture their own contents; Linux captures the visible screen rectangle.

## Safety and compatibility

Use `COMPUTER_USE_DRY_RUN=true` to exercise input paths without changing the desktop. Reads, including clipboard reads and screenshots, still access real data. The server also uses `COMPUTER_USE_FAILSAFE_CORNER`, `COMPUTER_USE_ALLOWED_APPS`, `COMPUTER_USE_BLOCKED_APPS`, `COMPUTER_USE_MAX_BATCH_STEPS` and `COMPUTER_USE_MAX_WIDTH`. The printed configuration enables the corner failsafe. The app lists govern actions and targeted reads. Full-display screenshots and window listings can contain sensitive data.

The Rust server rejects unknown input fields and requires an identifiable active window for foreground input. Background actions require an exact window ID and an unexpired reference from the most recent page for that window. They never fall back to foreground input. Never use these tools for credentials.

See the [agent workflow examples](../README.md#background-control) for native filtering, pagination, action verification by name, exact value, toggle state or disappearance, window-aware waits, checkbox diffs and structured errors. A window image is checked against its current bounds and the window under the requested point before mouse dispatch. On Windows this uses Win32 hit testing. An unpositioned button release remains available.

## Tests and measurements

Run from the repository root. The JavaScript scripts require the root dependencies and a built TypeScript server.

```sh
cd rust
cargo fmt --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release
cargo build --locked --release
node scripts/schema.mjs --check
node scripts/smoke.mjs
```

- On Windows, `node test/background-windows.mjs --rust` from the repository root runs two non-activating fixture windows and checks pagination beyond 250 controls, cross-window refs and verified actions. Omit `--rust` to test the TypeScript server.
- The Rust tests use a simulated desktop. The SDK smoke test checks the actual executable and tool contract without desktop input.
- After changing the TypeScript tools or key aliases, rebuild the TypeScript project, run `node scripts/schema.mjs` from this folder, and review the generated changes to `tools.json` and `keys.json`. Update the Rust handlers and tests for behavioral changes.
- On a desktop you can inspect, `node scripts/smoke.mjs --desktop` also checks real desktop reads, PNG dimensions, and zoom. On Windows it checks worker startup.
- `node scripts/bench.mjs` compares the two release servers through the same SDK client. It alternates launch order over four rounds, measures first status separately, warms each operation, then reports median elapsed milliseconds. Screenshots use JPEG quality 85 and a 1280-pixel width limit. It prints only timings and sample counts. Display content, system load and platform affect results. It does not measure input latency, CPU usage or memory usage.
