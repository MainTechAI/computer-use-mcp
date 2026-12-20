#!/usr/bin/env node
import path from "node:path";
import { fileURLToPath } from "node:url";
import { DrainingTransport } from "./stdio.js";
import { probe } from "./probe.js";
import { T3_SERVER_NAME } from "./registration.js";

import {
  installAgentDocs,
  parseTargetsArg,
  uninstallAgentDocs,
} from "./agentDocs.js";
import { createDesktopDriver } from "./drivers/index.js";
import { loadPolicyFromEnv } from "./policy.js";
import { createComputerUseServer, SERVER_NAME, SERVER_VERSION } from "./server.js";

function printHelp(): void {
  const text = `${SERVER_NAME} v${SERVER_VERSION}
Local native Computer Use MCP server for T3 Code (Windows, macOS, Linux).

Usage:
  computer-use-mcp-t3-code                        Start MCP server over stdio (default)
  computer-use-mcp-t3-code --probe                Verify stdio tool discovery and native status without a screenshot
  computer-use-mcp-t3-code --check                Run native driver diagnostics + self-test screenshot
  computer-use-mcp-t3-code --print-t3-config      Print T3 Code ~/.t3/userdata/settings.json snippet
  computer-use-mcp-t3-code --install-agent-docs   Install ${T3_SERVER_NAME} instructions & SKILL.md into Claude, Codex, and Antigravity
  computer-use-mcp-t3-code --uninstall-agent-docs Remove managed ${T3_SERVER_NAME} instructions & SKILL.md cleanly
  computer-use-mcp-t3-code --version              Print version
  computer-use-mcp-t3-code --help                 Print help

Options for --install-agent-docs / --uninstall-agent-docs:
  --targets=<list>          Comma-separated targets: claude,codex,antigravity,project,all (default: claude,codex,antigravity)
  --project-dir=<path>      Project root used when "project" or "all" is included (default: cwd)
  --all-t3-projects         Also sync every project folder under ~/.t3/projects
  --t3-projects-dir=<path>  Override ~/.t3/projects directory for --all-t3-projects
  --exclude=<csv>           Comma-separated project folder names to skip with --all-t3-projects
  --dry-run                 Preview changes without writing or deleting files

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

function readOptionValue(args: string[], flag: string): string | undefined {
  const prefix = `${flag}=`;
  for (let i = 0; i < args.length; i++) {
    if (args[i].startsWith(prefix)) {
      return args[i].slice(prefix.length);
    }
    if (args[i] === flag && i + 1 < args.length) {
      return args[i + 1];
    }
  }
  return undefined;
}

function printT3Config(): void {
  const entryPath = path.resolve(fileURLToPath(import.meta.url));
  const snippet = {
    mcpServers: {
      [T3_SERVER_NAME]: {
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
  const transport = new DrainingTransport();
  let closing = false;
  const shutdown = async () => {
    if (closing) return;
    closing = true;
    process.stdin.pause();
    const deadline = setTimeout(() => process.exit(1), 16_000);
    try {
      await transport.drain(15_000);
      await server.close();
    } finally {
      await driver.dispose();
      clearTimeout(deadline);
    }
  };
  const close = () => void shutdown().catch(() => { process.exitCode = 1; });
  process.on("SIGINT", close);
  process.on("SIGTERM", close);
  process.stdin.once("end", close);
  process.stdout.once("error", close);
  transport.onclose = close;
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
  if (args.includes("--probe")) {
    process.stdout.write(JSON.stringify(await probe(fileURLToPath(import.meta.url)), null, 2) + "\n");
    return;
  }
  if (args.includes("--check") || args.includes("doctor")) {
    await runDoctor();
    return;
  }
  if (args.includes("--install-agent-docs") || args.includes("install-agent-docs")) {
    const targets = parseTargetsArg(readOptionValue(args, "--targets"));
    const projectDir = readOptionValue(args, "--project-dir");
    const allT3Projects = args.includes("--all-t3-projects");
    const t3ProjectsDir = readOptionValue(args, "--t3-projects-dir");
    const excludeProjects = (readOptionValue(args, "--exclude") ?? "")
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    const dryRun = args.includes("--dry-run");
    const report = await installAgentDocs({
      targets,
      projectDir,
      allT3Projects,
      t3ProjectsDir,
      excludeProjects,
      dryRun,
    });
    process.stdout.write(JSON.stringify(report, null, 2) + "\n");
    return;
  }
  if (args.includes("--uninstall-agent-docs") || args.includes("uninstall-agent-docs")) {
    const targets = parseTargetsArg(readOptionValue(args, "--targets"));
    const projectDir = readOptionValue(args, "--project-dir");
    const allT3Projects = args.includes("--all-t3-projects");
    const t3ProjectsDir = readOptionValue(args, "--t3-projects-dir");
    const excludeProjects = (readOptionValue(args, "--exclude") ?? "")
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    const dryRun = args.includes("--dry-run");
    const report = await uninstallAgentDocs({
      targets,
      projectDir,
      allT3Projects,
      t3ProjectsDir,
      excludeProjects,
      dryRun,
    });
    process.stdout.write(JSON.stringify(report, null, 2) + "\n");
    return;
  }
  await runStdioServer();
}

main().catch((err) => {
  process.stderr.write(`[${SERVER_NAME}] Fatal error: ${err instanceof Error ? err.stack || err.message : String(err)}\n`);
  process.exit(1);
});
