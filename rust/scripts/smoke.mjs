// An actual MCP SDK client, with no input injection or clipboard reads.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFile, realpath } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { binary, call, connect } from "./client.mjs";

const config = JSON.parse(execFileSync(binary, ["--print-t3-config"], { encoding: "utf8" }));
assert.equal(await realpath(config.mcpServers["desktop-control"].command), await realpath(binary));

if (process.platform !== "win32") {
  const adapter = fileURLToPath(new URL("./driver.mjs", import.meta.url));
  const startup = execFileSync(process.execPath, [adapter], { input: "", encoding: "utf8" });
  assert.equal(JSON.parse(startup).ready, true);
}

const client = await connect("Rust");
try {
  const { tools } = await client.listTools();
  assert.deepEqual(tools, JSON.parse(await readFile(new URL("../tools.json", import.meta.url))));
  const invalid = await client.callTool({ name: "computer_mouse", arguments: { action: "oops" } });
  assert.equal(invalid.isError, true);
  const wait = await call(client, "wait", { ms: 50, screenshotAfter: false });
  assert.equal(JSON.parse(wait[0].text).waitedMs, 50);

  // Only opt into desktop reads on an interactive machine or a disposable display.
  if (process.argv.includes("--desktop")) {
    const status = JSON.parse((await call(client, "status"))[0].text);
    assert.equal(status.policy.dryRun, true);
    assert(status.displays.length > 0);
    const list = JSON.parse((await call(client, "windows", { action: "list" }))[0].text);
    assert.equal(list.windows.length, list.count);
    const [meta, image] = await call(client, "screenshot", {
      format: "png", maxWidth: 640, showCursor: false,
    });
    const check = ({ data, mimeType }, { capture }) => {
      assert.equal(mimeType, "image/png");
      const bytes = Buffer.from(data, "base64");
      assert.equal(bytes.readUInt32BE(), 0x89504e47);
      assert.equal(bytes.readUInt32BE(16), capture.imageWidth);
      assert.equal(bytes.readUInt32BE(20), capture.imageHeight);
      assert.equal(bytes.toString("ascii", bytes.length - 8, bytes.length - 4), "IEND");
      assert(Math.abs(capture.imageWidth * capture.scaleX - capture.sourceWidth) < 0.001);
    };
    const screen = JSON.parse(meta.text);
    check(image, screen);
    const [detail, zoom] = await call(client, "zoom", { x1: 0, y1: 0, x2: 32, y2: 32 });
    const region = JSON.parse(detail.text);
    check(zoom, region);
    assert.equal(region.capture.sourceWidth, Math.ceil(32 * screen.capture.scaleX));
    assert.equal(region.capture.originX, screen.capture.originX);
    if (process.platform === "win32") {
      // Includes an explicit worker ping, even though Windows capture runs in Rust.
      execFileSync(binary, ["--check"]);
    }
  }
  console.log("MCP smoke tests passed");
} finally {
  await client.close();
}
