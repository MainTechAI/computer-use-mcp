import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";

const dir = mkdtempSync(join(tmpdir(), "computer-use-package-"));
const npm = (...args) => execFileSync(process.execPath, [process.env.npm_execpath, ...args], { encoding: "utf8" });
const client = new Client({ name: "package-test", version: "1" });
try {
  const [{ filename }] = JSON.parse(npm("pack", "--json", "--pack-destination", dir));
  npm("install", "--ignore-scripts", "--prefix", dir, "--no-audit", join(dir, filename));
  const root = join(dir, "node_modules", "computer-use-mcp-t3-code");
  assert.ok(existsSync(join(root, "native/windows/worker.ps1")));
  assert.ok(existsSync(join(root, "native/macos/background.swift")));
  assert.ok(existsSync(join(root, "native/linux/background.py")));
  const { mcpServers } = JSON.parse(execFileSync(process.execPath, [
    join(root, "dist/index.js"), "--print-t3-config",
  ], { encoding: "utf8", cwd: dir }));
  assert.deepEqual(Object.keys(mcpServers), ["desktop-control"]);
  const registration = mcpServers["desktop-control"];
  assert.equal(registration.env.COMPUTER_USE_FAILSAFE_CORNER, "true");
  await client.connect(new StdioClientTransport({ ...registration, cwd: dir }));
  const { tools } = await client.listTools();
  assert.ok(tools.some(tool => tool.name === "computer_screenshot"));
  assert.ok(tools.some(tool => tool.name === "computer_background"));
  const result = await client.callTool({ name: "computer_wait", arguments: { ms: 50, screenshotAfter: false } });
  assert.equal(result.isError ?? false, false);
  assert.equal(JSON.parse(result.content[0].text).waitedMs, 50);
  const messages = [1, 2].map(id => JSON.stringify({
    jsonrpc: "2.0", id, method: "tools/call",
    params: { name: "computer_wait", arguments: { ms: id * 50, screenshotAfter: false } },
  }));
  const replies = execFileSync(process.execPath, [join(root, "dist/index.js")], {
    input: messages.join("\n") + "\n", encoding: "utf8", timeout: 10000,
  }).trim().split("\n").map(line => JSON.parse(line));
  assert.deepEqual(replies.map(r => r.id).sort(), [1, 2]);
  assert.ok(replies.every(r => r.result && !r.result.isError));
  console.log("Installed tarball, negotiated MCP and called computer_wait.");
} finally {
  await client.close();
  rmSync(dir, { recursive: true, force: true });
}
