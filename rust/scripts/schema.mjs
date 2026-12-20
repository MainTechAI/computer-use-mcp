// Generate the checked-in MCP contract from the public tools/list response.
import assert from "node:assert/strict";
import { readFile, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";
import { normalizeKeyName } from "../../dist/keys.js";

async function exportContract(name, value) {
  const file = new URL("../" + name, import.meta.url);
  if (process.argv.includes("--check")) {
    assert.deepEqual(JSON.parse(await readFile(file, "utf8")), value);
  } else {
    await writeFile(file, JSON.stringify(value, null, 2) + "\n");
  }
}

const client = new Client({ name: "schema-export", version: "1" });
try {
  await client.connect(new StdioClientTransport({
    command: process.execPath,
    args: [fileURLToPath(new URL("../../dist/index.js", import.meta.url))],
    env: { ...process.env, COMPUTER_USE_MAX_BATCH_STEPS: "20" },
  }));
  const { tools } = await client.listTools();
  await exportContract("tools.json", tools);
  const keys = await readFile(new URL("../../src/keys.ts", import.meta.url), "utf8");
  const names = Array.from(keys.matchAll(/^  (\w+): "/gm), match => match[1]);
  assert(names.length > 70, "Check the key alias export");
  await exportContract("keys.json", Object.fromEntries(names.map(k => [k, normalizeKeyName(k)])));
} finally {
  await client.close();
}
