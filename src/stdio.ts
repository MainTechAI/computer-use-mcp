import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";
import type { JSONRPCMessage } from "@modelcontextprotocol/sdk/types.js";

// A client can close its input pipe immediately after writing a request. Count
// from dispatch through the response write, including SDK validation and errors.
export class DrainingTransport extends StdioServerTransport {
  private readonly pending = new Set<string | number>();
  private drained?: () => void;

  override async start() {
    const dispatch = this.onmessage;
    this.onmessage = (message) => {
      if ("method" in message && "id" in message) this.pending.add(message.id);
      dispatch?.(message);
    };
    await super.start();
  }

  override async send(message: JSONRPCMessage) {
    try {
      await super.send(message);
    } finally {
      if (!("method" in message) && message.id != null) {
        this.pending.delete(message.id);
        if (!this.pending.size) this.drained?.();
      }
    }
  }

  async drain(timeout: number) {
    if (!this.pending.size) return;
    await new Promise<void>((resolve) => {
      const timer = setTimeout(resolve, timeout);
      this.drained = () => {
        clearTimeout(timer);
        resolve();
      };
    });
  }
}
