import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";
import { T3_SERVER_NAME } from "./registration.js";

export async function probe(entry: string) {
  const client = new Client({ name: "computer-use-diagnostics", version: "1" });
  try {
    await client.connect(new StdioClientTransport({
      command: process.execPath,
      args: [entry],
      env: Object.fromEntries(Object.entries(process.env).filter((kv): kv is [string, string] => kv[1] !== undefined)),
    }));
    const { tools } = await client.listTools();
    const status = await client.callTool({ name: "computer_status", arguments: {} });
    if (status.isError) throw new Error("computer_status failed. Run --check for native diagnostics.");
    return {
      ok: true,
      transport: "stdio",
      server: client.getServerVersion(),
      tools: tools.map(tool => tool.name),
      nativeStatus: "ready",
      next: `This checks a new local connection. If your agent lacks these tools, check that ${T3_SERVER_NAME} is enabled for its provider and reconnect the session.`,
    };
  } finally {
    await client.close();
  }
}
