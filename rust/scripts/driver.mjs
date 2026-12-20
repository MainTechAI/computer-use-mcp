// Thin adapter for the repository's existing macOS and Linux platform drivers.
// Rust owns MCP, policy, window selection, coordinates, batch and ref state.
import { createInterface } from "node:readline";
import { createDesktopDriver } from "../../dist/drivers/index.js";

const driver = createDesktopDriver();
const send = data => process.stdout.write(JSON.stringify(data) + "\n");

async function dispatch(method, params) {
  switch (method) {
    case "windowAtPoint": return driver.windowAtPoint(params);
    case "listWindows": return { windows: await driver.listWindows() };
    case "getClipboard": return { text: await driver.getClipboard() };
    case "setClipboard": return driver.setClipboard(params.text);
    case "keyDown": case "keyUp": return driver[method](params.key);
    case "focusWindow": case "minimizeWindow": case "maximizeWindow":
    case "restoreWindow": case "closeWindow": return driver[method](params.id);
    case "getStatus": case "getActiveWindow": case "getCursorPosition":
    case "screenshot": case "mouseMove": case "mouseClick": case "mouseDown":
    case "mouseUp": case "mouseDrag": case "mouseScroll": case "typeText":
    case "keyPress": case "keyHold": case "resizeWindow": case "launchApp":
    case "getUiTree": case "background": return driver[method](params);
    default: throw new Error("Unsupported platform operation");
  }
}

send({ ready: true });
for await (const line of createInterface({ input: process.stdin, crlfDelay: Infinity })) {
  const { id, method, params } = JSON.parse(line);
  try {
    send({ id, ok: true, result: await dispatch(method, params) ?? null });
  } catch (error) {
    send({ id, ok: false, error: error.message });
  }
}
await driver.dispose();
