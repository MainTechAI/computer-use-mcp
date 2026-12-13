#!/usr/bin/env node
import path from "node:path";
import { fileURLToPath } from "node:url";
import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";

import { createDesktopDriver } from "./drivers/index.js";
import { loadPolicyFromEnv } from "./policy.js";
import { createComputerUseServer, SERVER_NAME, SERVER_VERSION } from "./server.js";

function printHelp(): void {
  const text = `${SERVER_NAME} v${SERVER_VERSION}
Local native Computer Use MCP server for T3 Code (Windows, macOS, Linux).

Usage:
  computer-use-mcp-t3-code                  Start MCP server over stdio (default)
  computer-use-mcp-t3-code --check          Run native driver diagnostics + self-test screenshot
  computer-use-mcp-t3-code --print-t3-config Print T3 Code ~/.t3/userdata/settings.json snippet
  computer-use-mcp-t3-code --version        Print version
  computer-use-mcp-t3-code --help           Print help

Environment variables:
  COMPUTER_USE_ALLOWED_APPS      Optional CSV allowlist of process names/window titles
  COMPUTER_USE_BLOCKED_APPS      CSV blocklist (default blocks common password managers)
  COMPUTER_USE_FAILSAFE_CORNER   "true" to block input when mouse is at top-left (<=2, <=2)
  COMPUTER_USE_MAX_WIDTH         Default screenshot max width in pixels (default: 1280)
  COMPUTER_USE_MAX_BATCH_STEPS   Max steps per computer_batch call (default: 20)
  COMPUTER_USE_DRY_RUN           "true" to validate input actions without injecting OS events
`;
  process.stdout.write(text);
}

function printT3Config(): void {
  const entryPath = path.resolve(fileURLToPath(import.meta.url));
  const snippet = {
    mcpServers: {
      "computer-use": {
        command: process.execPath,
        args: [entryPath],
        env: {
          COMPUTER_USE_FAILSAFE_CORNER: "true",
          COMPUTER_USE_MAX_WIDTH: "1280",
        },
      },
    },
  };
  process.stdout.write(JSON.stringify(snippet, null, 2) + "\n");
}

async function runDoctor(): Promise<void> {
  const driver = createDesktopDriver();
  try {
    const start = Date.now();
    const status = await driver.getStatus();
    const statusMs = Date.now() - start;

    const shotStart = Date.now();
    const shot = await driver.screenshot({ maxWidth: 1280, format: "jpeg", quality: 80, showCursor: true });
    const shotMs = Date.now() - shotStart;

    const windows = await driver.listWindows();

    const report = {
      ok: true,
      server: `${SERVER_NAME}@${SERVER_VERSION}`,
      platform: status.platform,
      driverName: status.driverName,
      dpiAware: status.dpiAware,
      permissions: status.permissions,
      virtualBounds: status.virtualBounds,
      displays: status.displays,
      cursor: status.cursor,
      activeWindow: status.activeWindow,
      visibleWindowsCount: windows.length,
      policy: loadPolicyFromEnv(),
      selfTest: {
        statusMs,
        screenshotMs: shotMs,
        screenshotBytes: Buffer.from(shot.base64, "base64").byteLength,
        screenshotMapping: shot.mapping,
      },
    };
    process.stdout.write(JSON.stringify(report, null, 2) + "\n");
  } finally {
    await driver.dispose();
  }
}

async function runStdioServer(): Promise<void> {
  const driver = createDesktopDriver();
  const server = createComputerUseServer({ driver });
  const transport = new StdioServerTransport();

  const cleanup = async () => {
    try {
      await driver.dispose();
    } catch {
      // ignore
    }
  };

  process.on("SIGINT", () => {
    void cleanup().finally(() => process.exit(0));
  });
  process.on("SIGTERM", () => {
    void cleanup().finally(() => process.exit(0));
  });
  process.stdin.on("end", () => {
    void cleanup();
  });

  await server.connect(transport);
}

async function main(): Promise<void> {
  const args = process.argv.slice(2);
  if (args.includes("--help") || args.includes("-h")) {
    printHelp();
    return;
  }
  if (args.includes("--version") || args.includes("-v")) {
    process.stdout.write(`${SERVER_VERSION}\n`);
    return;
  }
  if (args.includes("--print-t3-config")) {
    printT3Config();
    return;
  }
  if (args.includes("--check") || args.includes("doctor")) {
    await runDoctor();
    return;
  }
  await runStdioServer();
}

main().catch((err) => {
  process.stderr.write(`[${SERVER_NAME}] Fatal error: ${err instanceof Error ? err.stack || err.message : String(err)}\n`);
  process.exit(1);
});
