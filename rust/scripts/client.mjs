import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";
import { fileURLToPath } from "node:url";

const path = relative => fileURLToPath(new URL(relative, import.meta.url));
export const binary = path("../target/release/desktop-control" + (process.platform === "win32" ? ".exe" : ""));

export async function connect(kind) {
  const client = new Client({ name: "desktop-control-test", version: "1.0" });
  const transport = new StdioClientTransport({
    command: kind === "Rust" ? binary : process.execPath,
    args: kind === "Rust" ? [] : [path("../../dist/index.js")],
    env: { ...process.env, COMPUTER_USE_DRY_RUN: "true", COMPUTER_USE_MAX_BATCH_STEPS: "20" },
  });
  await client.connect(transport);
  return client;
}

export async function call(client, name, args = {}) {
  const response = await client.callTool({ name: "computer_" + name, arguments: args });
  if (response.isError) throw new Error(name + " failed");
  return response.content;
}
