// Opt-in interactive Windows test. Only act on the fixture process we just spawned.
import { binary } from "../rust/scripts/client.mjs";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";

const client = new Client({ name: "background-test", version: "1" });
async function call(name, args = {}) {
  const response = await client.callTool({ name, arguments: args });
  assert.ok(!response.isError, response.content[0].text);
  return name === "computer_ui_tree" ? response.content[0].text : JSON.parse(response.content[0].text);
}
let fixture;
try {
  await client.connect(new StdioClientTransport(process.argv.includes("--rust")
    ? { command: binary, args: [] }
    : { command: process.execPath, args: ["dist/index.js"] }));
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
  let windowId, denseId;
  for (let i = 0; i < 75 && (!windowId || !denseId); i++) {
    const { windows } = await call("computer_windows", { action: "list" });
    windowId = windows.find(w => w.pid === fixture.pid && w.title === "MCP background fixture")?.id;
    denseId = windows.find(w => w.pid === fixture.pid && w.title === "MCP pagination fixture")?.id;
    if (!windowId || !denseId) await sleep(100);
  }
  assert.ok(windowId && denseId, "Fixtures not visible");
  const inspect = async () => (await call("computer_background", { windowId, action: "inspect" })).controls;
  const controls = await inspect();
  assert.ok(!controls.some(c => c.name === "Protected"));
  // This inspection must not invalidate controls from the first window.
  const dense = { windowId: denseId, action: "inspect", query: "Page item", roles: ["Button"] };
  async function measure(label, args) {
    const start = performance.now();
    const result = await call("computer_background", args);
    console.log(label, Math.round(performance.now() - start), "ms");
    return result;
  }
  const small = await measure("Cold search", { ...dense, maxControls: 5, offset: 250 });
  assert.equal(small.controls.length, 5);
  assert.equal(small.matchedControls, 260);
  const page = await measure("Full page", dense);
  assert.equal(page.nextOffset, 250);
  assert.equal(page.matchedControls, 260);
  const last = await measure("Last page", { ...dense, offset: page.nextOffset });
  assert.equal(last.controls.length, 10);
  const tail = await measure("Exact search", { ...dense, query: last.controls[9].name });
  assert.equal(tail.controls.length, 1);
  assert.equal(tail.controls[0].name, last.controls[9].name);
  const diff = () => call("computer_ui_tree", { windowId, query: "Option", diff: true });
  assert.match(await diff(), /toggle=Off/);
  const before = await call("computer_status");
  assert.notEqual(before.activeWindow?.id, windowId);
  for (const [name, action, condition, text] of [
    ["Input", "setValue", { value: "T3 ✓" }, "T3 ✓"],
    ["Option", "toggle", { toggleState: "On" }],
    ["Apply", "invoke", { absent: true }],
  ]) {
    const control = controls.find(c => c.name === name);
    assert.ok(control?.actions.includes(action), JSON.stringify(controls));
    const verify = { untilText: name, timeoutMs: 2000, ...condition };
    const result = await call("computer_background", { windowId, action, ref: control.ref, text, verify });
    assert.equal(result.verified, true, JSON.stringify(result));
    if (action === "setValue") {
      const updated = await measure("Changed name", { ...dense, query: "Updated item" });
      assert.equal(updated.controls.length, 1);
    }
    if (action === "toggle") {
      const changes = await diff();
      assert.match(changes, /Changes \(\+1, -1\)/);
      assert.match(changes, /- .*toggle=Off/);
      assert.match(changes, /\+ .*toggle=On/);
      const unmet = await call("computer_wait", { windowId, untilText: "Option", toggleState: "Off", ms: 50, screenshotAfter: false });
      assert.deepEqual(unmet.observed, { name: "Option", role: "CheckBox", enabled: true, toggleState: "On" });
    }
    assert.equal(result.dispatched, true);
    assert.equal(result.focusChanged, false, action + " changed focus");
    assert.equal(result.cursorChanged, false, action + " moved cursor");
  }
  const waited = await call("computer_wait", { windowId, untilText: "Passed", ms: 2000, screenshotAfter: false });
  assert.equal(waited.matched, true);
  const after = await call("computer_status");
  assert.equal(after.activeWindow?.id, before.activeWindow?.id);
  assert.deepEqual(after.cursor, before.cursor);
  const added = await measure("Changed structure", { ...dense, query: "New item" });
  assert.equal(added.controls.length, 1);
  const final = await inspect();
  assert.ok(final.some(c => c.name === "Passed"), JSON.stringify(final));
  console.log("Pagination, cross-window refs, edit, toggle and verified invoke passed. Cursor and foreground window unchanged.");
} finally {
  fixture?.kill();
  await client.close();
}
