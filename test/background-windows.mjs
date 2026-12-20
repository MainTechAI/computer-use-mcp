// Opt-in interactive Windows test. Only act on the fixture process we just spawned.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";

const client = new Client({ name: "background-test", version: "1" });
async function call(name, args = {}) {
  const response = await client.callTool({ name, arguments: args });
  assert.ok(!response.isError, response.content[0].text);
  return JSON.parse(response.content[0].text);
}
let fixture;
try {
  await client.connect(new StdioClientTransport({ command: process.execPath, args: ["dist/index.js"] }));
  let { cursor } = await call("computer_status");
  let idleSince = Date.now();
  const deadline = idleSince + 30000;
  while (Date.now() - idleSince < 1200) {
    assert.ok(Date.now() < deadline, "Pointer is busy. Run when idle.");
    await sleep(250);
    const current = (await call("computer_status")).cursor;
    if (cursor.x !== current.x || cursor.y !== current.y) idleSince = Date.now();
    cursor = current;
  }
  fixture = spawn("powershell.exe", ["-NoProfile", "-STA", "-File", "test/background-windows.ps1"],
    { windowsHide: true, stdio: ["ignore", "ignore", "inherit"] });
  let windowId;
  for (let i = 0; i < 30 && !windowId; i++) {
    const { windows } = await call("computer_windows", { action: "list" });
    windowId = windows.find(w => w.pid === fixture.pid && w.title === "MCP background fixture")?.id;
    if (!windowId) await sleep(100);
  }
  assert.ok(windowId, "Fixture not visible");
  const inspect = async () => (await call("computer_background", { windowId, action: "inspect" })).controls;
  const controls = await inspect();
  assert.ok(!controls.some(c => c.name === "Protected"));
  const before = await call("computer_status");
  assert.notEqual(before.activeWindow?.id, windowId);
  for (const [name, action, text] of [["Input", "setValue", "T3 ✓"], ["Option", "toggle"], ["Apply", "invoke"]]) {
    const control = controls.find(c => c.name === name);
    assert.ok(control?.actions.includes(action), JSON.stringify(controls));
    const result = await call("computer_background", { windowId, action, ref: control.ref, text });
    assert.equal(result.dispatched, true);
    assert.equal(result.focusChanged, false, action + " changed focus");
    assert.equal(result.cursorChanged, false, action + " moved cursor");
  }
  await sleep(200);
  const final = await inspect();
  assert.ok(final.some(c => c.name === "Passed"), JSON.stringify(final));
  const after = await call("computer_status");
  assert.equal(after.activeWindow?.id, before.activeWindow?.id);
  assert.deepEqual(after.cursor, before.cursor);
  console.log("Background edit, toggle and invoke passed. Cursor and foreground window unchanged.");
} finally {
  fixture?.kill();
  await client.close();
}
