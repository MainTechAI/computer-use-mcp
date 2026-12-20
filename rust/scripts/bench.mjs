// Read-only end-to-end timings. Never log window titles, clipboard data or images.
import assert from "node:assert/strict";
import { call, connect } from "./client.mjs";

const samples = { TypeScript: {}, Rust: {} };
async function measure(kind, key, fn) {
  const start = performance.now();
  const result = await fn();
  (samples[kind][key] ??= []).push(performance.now() - start);
  return result;
}

const kinds = Object.keys(samples);
for (let round = 0; round < 4; round++) {
  for (const kind of kinds) {
    let client;
    try {
      await measure(kind, "start + list", async () => {
        client = await connect(kind);
        assert.equal((await client.listTools()).tools.length, 11);
      });
      const first = await measure(kind, "first status", () => call(client, "status"));
      assert.equal(JSON.parse(first[0].text).policy.dryRun, true);
      for (const [key, count, name, args] of [
        ["warm status", 10, "status", {}],
        ["windows", 10, "windows", { action: "list" }],
        ["JPEG", 5, "screenshot", { format: "jpeg", quality: 85, maxWidth: 1280 }],
      ]) {
        await call(client, name, args);
        for (let i = 0; i < count; i++) {
          const content = await measure(kind, key, () => call(client, name, args));
          if (key === "JPEG") {
            assert.equal(content[1].mimeType, "image/jpeg");
            assert(content[1].data.startsWith("/9j/"));
            assert(JSON.parse(content[0].text).capture.imageWidth <= 1280);
          }
        }
      }
    } finally {
      await client?.close();
    }
  }
  kinds.reverse();
}

const median = values => {
  const sorted = values.toSorted((a, b) => a - b);
  const mid = Math.floor(values.length / 2);
  return ((sorted[mid] + sorted[(values.length - 1) - mid]) / 2).toFixed(2);
};
console.log("Median milliseconds per request, including client and transport");
console.table(Object.keys(samples.Rust).map(operation => ({
  operation, n: samples.Rust[operation].length,
  TypeScript: median(samples.TypeScript[operation]), Rust: median(samples.Rust[operation]),
})));
