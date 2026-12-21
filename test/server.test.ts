import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { describe, expect, it, vi } from "vitest";

import { DEFAULT_POLICY, type SafetyPolicyConfig } from "../src/policy.js";
import { createComputerUseServer } from "../src/server.js";
import type {
  BackgroundRequest,
  BackgroundResult,
  DesktopDriver,
  DisplayInfo,
  DriverStatus,
  KeyHoldOptions,
  KeyPressOptions,
  LaunchAppOptions,
  MouseButtonOptions,
  MouseClickOptions,
  MouseDragOptions,
  MouseMoveOptions,
  MouseScrollOptions,
  Point,
  ScreenshotOptions,
  ScreenshotResult,
  TypeTextOptions,
  UiTreeOptions,
  UiTreeResult,
  WindowInfo,
  WindowResizeOptions,
} from "../src/types.js";

class MockDesktopDriver implements DesktopDriver {
  readonly platform = "windows" as const;
  readonly driverName = "mock-driver";

  cursor: Point = { x: 400, y: 300 };
  clipboard = "initial clipboard";
  events: Array<{ method: string; args: unknown }> = [];
  windows: WindowInfo[] = [
    {
      id: "101",
      pid: 1001,
      processName: "notepad",
      title: "notes.txt - Notepad",
      bounds: { x: 100, y: 100, width: 900, height: 600 },
      isMinimized: false,
      isFocused: true,
    },
    {
      id: "202",
      pid: 2002,
      processName: "1Password",
      title: "1Password Vault",
      bounds: { x: 200, y: 200, width: 600, height: 500 },
      isMinimized: false,
      isFocused: false,
    },
  ];

  async getDisplays(): Promise<DisplayInfo[]> {
    return [
      {
        index: 0,
        id: "DISPLAY1",
        name: "DISPLAY1",
        primary: true,
        bounds: { x: 0, y: 0, width: 1920, height: 1080 },
        workArea: { x: 0, y: 0, width: 1920, height: 1040 },
        scaleFactor: 1.5,
      },
    ];
  }

  async getStatus(): Promise<DriverStatus> {
    return {
      platform: "windows",
      driverName: this.driverName,
      dpiAware: true,
      virtualBounds: { x: 0, y: 0, width: 1920, height: 1080 },
      displays: await this.getDisplays(),
      cursor: this.cursor,
      activeWindow: this.windows.find((w) => w.isFocused) ?? null,
      permissions: {
        screenCapture: "not_required",
        inputControl: "not_required",
        accessibility: "not_required",
      },
    };
  }

  async getCursorPosition(): Promise<Point> {
    return this.cursor;
  }

  async screenshot(options: ScreenshotOptions = {}): Promise<ScreenshotResult> {
    this.events.push({ method: "screenshot", args: options });
    const originX = options.region?.x ?? 0;
    const originY = options.region?.y ?? 0;
    const sourceWidth = options.region?.width ?? 1920;
    const sourceHeight = options.region?.height ?? 1080;
    const maxW = options.maxWidth ?? 1280;
    const ratio = sourceWidth > maxW ? maxW / sourceWidth : 1;
    const imageWidth = Math.round(sourceWidth * ratio);
    const imageHeight = Math.round(sourceHeight * ratio);

    return {
      base64: Buffer.from("fake-image-bytes").toString("base64"),
      mimeType: options.format === "png" ? "image/png" : "image/jpeg",
      cursor: this.cursor,
      activeWindow: this.windows.find((w) => w.isFocused) ?? null,
      mapping: {
        originX,
        originY,
        sourceWidth,
        sourceHeight,
        imageWidth,
        imageHeight,
        scaleX: sourceWidth / imageWidth,
        scaleY: sourceHeight / imageHeight,
        displayIndex: options.region ? null : 0,
        label: options.region ? "region" : "display:0",
        capturedAt: Date.now(),
      },
    };
  }

  async mouseMove(options: MouseMoveOptions): Promise<Point> {
    this.events.push({ method: "mouseMove", args: options });
    this.cursor = { x: options.x, y: options.y };
    return this.cursor;
  }

  async mouseClick(options: MouseClickOptions): Promise<Point> {
    this.events.push({ method: "mouseClick", args: options });
    if (options.x !== undefined && options.y !== undefined) {
      this.cursor = { x: options.x, y: options.y };
    }
    return this.cursor;
  }

  async mouseDown(options: MouseButtonOptions): Promise<Point> {
    this.events.push({ method: "mouseDown", args: options });
    return this.cursor;
  }

  async mouseUp(options: MouseButtonOptions): Promise<Point> {
    this.events.push({ method: "mouseUp", args: options });
    return this.cursor;
  }

  async mouseDrag(options: MouseDragOptions): Promise<Point> {
    this.events.push({ method: "mouseDrag", args: options });
    this.cursor = { x: options.toX, y: options.toY };
    return this.cursor;
  }

  async mouseScroll(options: MouseScrollOptions): Promise<Point> {
    this.events.push({ method: "mouseScroll", args: options });
    return this.cursor;
  }

  async typeText(options: TypeTextOptions): Promise<void> {
    this.events.push({ method: "typeText", args: options });
  }

  async keyPress(options: KeyPressOptions): Promise<void> {
    this.events.push({ method: "keyPress", args: options });
  }

  async keyDown(key: string): Promise<void> {
    this.events.push({ method: "keyDown", args: { key } });
  }

  async keyUp(key: string): Promise<void> {
    this.events.push({ method: "keyUp", args: { key } });
  }

  async keyHold(options: KeyHoldOptions): Promise<void> {
    this.events.push({ method: "keyHold", args: options });
  }

  async listWindows(): Promise<WindowInfo[]> {
    return this.windows;
  }

  async getActiveWindow(): Promise<WindowInfo | null> {
    return this.windows.find((w) => w.isFocused) ?? null;
  }

  async focusWindow(id: string): Promise<WindowInfo | null> {
    this.events.push({ method: "focusWindow", args: { id } });
    for (const w of this.windows) w.isFocused = w.id === id;
    return this.getActiveWindow();
  }

  async minimizeWindow(id: string): Promise<void> {
    this.events.push({ method: "minimizeWindow", args: { id } });
  }

  async maximizeWindow(id: string): Promise<void> {
    this.events.push({ method: "maximizeWindow", args: { id } });
  }

  async restoreWindow(id: string): Promise<void> {
    this.events.push({ method: "restoreWindow", args: { id } });
  }

  async resizeWindow(options: WindowResizeOptions): Promise<void> {
    this.events.push({ method: "resizeWindow", args: options });
  }

  async closeWindow(id: string): Promise<void> {
    this.events.push({ method: "closeWindow", args: { id } });
  }

  async launchApp(options: LaunchAppOptions): Promise<{ pid: number | null; target: string }> {
    this.events.push({ method: "launchApp", args: options });
    return { pid: 4242, target: options.target };
  }

  async getUiTree(options?: UiTreeOptions): Promise<UiTreeResult> {
    return {
      window: this.windows.find(w => options?.windowId ? w.id === options.windowId : w.isFocused) ?? null,
      truncated: false,
      elements: [
        {
          ref: 1,
          role: "Button",
          name: "Save",
          isEnabled: true,
          isOffscreen: false,
          bounds: { x: 600, y: 400, width: 80, height: 30 },
          center: { x: 640, y: 415 },
          depth: 1,
        },
        {
          ref: 2,
          role: "Edit",
          name: "Password",
          value: "[REDACTED]",
          isPassword: true,
          isEnabled: true,
          isOffscreen: false,
          bounds: { x: 600, y: 450, width: 200, height: 30 },
          center: { x: 700, y: 465 },
          depth: 1,
        },
      ],
    };
  }

  async getClipboard(): Promise<string> {
    return this.clipboard;
  }

  async setClipboard(text: string): Promise<void> {
    this.clipboard = text;
  }

  async background(request: BackgroundRequest): Promise<BackgroundResult> {
    this.events.push({ method: "background", args: request });
    if (request.action !== "inspect") return {};
    return { controls: [
      { key: "private-button", name: "Apply", role: "Button", actions: ["invoke"] },
      { key: "private-input", name: "Input", role: "Edit", actions: ["setValue"] },
    ] };
  }

  async dispose(): Promise<void> {}
}

async function setupTestPair(policy?: Partial<SafetyPolicyConfig>) {
  const driver = new MockDesktopDriver();
  const server = createComputerUseServer({
    driver,
    policy: { ...DEFAULT_POLICY, ...policy },
  });
  const client = new Client({ name: "test-client", version: "1.0.0" });
  const [clientTransport, serverTransport] = InMemoryTransport.createLinkedPair();
  await server.connect(serverTransport);
  await client.connect(clientTransport);
  return { driver, server, client };
}

describe("Computer Use MCP server", () => {
  it("exposes all 11 computer_* tools", async () => {
    const { client } = await setupTestPair();
    const { tools } = await client.listTools();
    const names = tools.map((t) => t.name).sort();
    expect(names).toEqual([
      "computer_background",
      "computer_batch",
      "computer_clipboard",
      "computer_keyboard",
      "computer_mouse",
      "computer_screenshot",
      "computer_status",
      "computer_ui_tree",
      "computer_wait",
      "computer_windows",
      "computer_zoom",
    ]);
  });

  it("dispatches background actions to a specific inactive window without global input", async () => {
    const { client, driver } = await setupTestPair();
    driver.windows.push({ ...driver.windows[0], id: "303", isFocused: false });
    const call = (action: string, ref?: string, text?: string) =>
      client.callTool({ name: "computer_background", arguments: { windowId: "303", action, ref, text } });
    const response = await call("inspect");
    const data = (response.content as Array<{ text: string }>)[0].text;
    expect(data).not.toContain("private-");
    const [button, field] = JSON.parse(data).controls;
    expect((await call("invoke", button.ref)).isError).toBeFalsy();
    expect((await call("setValue", field.ref, "")).isError).toBeFalsy();
    expect(driver.events.map(e => e.method)).toEqual(["background", "background", "background"]);
    expect(driver.events[2].args).toMatchObject({ window: { id: "303" }, key: "private-input", text: "" });
    expect(driver.cursor).toEqual({ x: 400, y: 300 });
    expect((await driver.getActiveWindow())?.id).toBe("101");
    await client.close();
  });

  it("rejects stale, mismatched and unsupported background actions and enforces safety", async () => {
    const { client, driver } = await setupTestPair({ failsafeCorner: true, allowedApps: ["notepad"] });
    driver.windows.push({ ...driver.windows[0], id: "404", processName: "other", title: "Other" });
    const call = (windowId: string, action: string, ref?: string, text?: string) =>
      client.callTool({ name: "computer_background", arguments: { windowId, action, ref, text } });
    for (const id of ["202", "404", "unknown", " "]) expect((await call(id, "inspect")).isError).toBe(true);
    const inspect = async () => JSON.parse(((await call("101", "inspect")).content as Array<{ text: string }>)[0].text).controls;
    const [old] = await inspect();
    const [button, field] = await inspect();
    expect((await call("101", "invoke", old.ref)).isError).toBe(true);
    expect((await call("101", "toggle", button.ref)).isError).toBe(true);
    expect((await call("101", "setValue", field.ref)).isError).toBe(true);
    expect((await call("101", "invoke", button.ref, "ignored")).isError).toBe(true);
    driver.cursor = { x: 0, y: 0 };
    expect((await call("101", "invoke", button.ref)).isError).toBe(true);
    driver.cursor = { x: 50, y: 50 };
    driver.windows[0].pid++;
    expect((await call("101", "invoke", button.ref)).isError).toBe(true);
    expect(driver.events).toHaveLength(2);
    await client.close();
  });

  it("reports native failures without foreground fallback and rejects expired refs", async () => {
    const { client, driver } = await setupTestPair();
    const name = "computer_background";
    const inspected = await client.callTool({ name, arguments: { windowId: "101", action: "inspect" } });
    const ref = JSON.parse((inspected.content as Array<{ text: string }>)[0].text).controls[0].ref;
    const invoke = () => client.callTool({ name, arguments: { windowId: "101", action: "invoke", ref } });
    const native = vi.spyOn(driver, "background").mockRejectedValueOnce(new Error("Control disappeared"));
    expect((await invoke()).isError).toBe(true);
    const now = vi.spyOn(Date, "now").mockReturnValue(Date.now() + 61000);
    try {
      expect((await invoke()).isError).toBe(true);
      expect(native).toHaveBeenCalledTimes(1);
      expect(driver.events.map(e => e.method)).toEqual(["background"]);
    } finally {
      now.mockRestore();
      await client.close();
    }
  });

  it("validates dry runs without writing field contents or echoing text", async () => {
    const { client, driver } = await setupTestPair({ dryRun: true });
    const name = "computer_background";
    const inspected = await client.callTool({ name, arguments: { windowId: "101", action: "inspect" } });
    const ref = JSON.parse((inspected.content as Array<{ text: string }>)[0].text).controls[1].ref;
    const response = await client.callTool({ name, arguments: { windowId: "101", action: "setValue", ref, text: "sample" } });
    expect(JSON.stringify(response)).toContain("dryRun");
    expect(JSON.stringify(response)).not.toContain("sample");
    expect(driver.events).toHaveLength(1);
    await client.close();
  });

  it("maps screenshot image coordinates accurately into physical mouse clicks and zoom crops", async () => {
    const { client, driver } = await setupTestPair();

    // 1. Take screenshot (1920x1080 -> 1280x720, scale=1.5)
    const shotRes = await client.callTool({ name: "computer_screenshot", arguments: {} });
    expect(shotRes.isError).toBeFalsy();
    const content = shotRes.content as Array<{ type: string; text?: string; mimeType?: string }>;
    expect(content).toHaveLength(2);
    expect(content[0].type).toBe("text");
    expect(content[1].type).toBe("image");
    expect(content[1].mimeType).toBe("image/jpeg");

    // 2. Click at image (640, 360) -> should click physical (960, 540)
    const clickRes = await client.callTool({
      name: "computer_mouse",
      arguments: { action: "left_click", x: 640, y: 360 },
    });
    expect(clickRes.isError).toBeFalsy();
    expect(driver.cursor).toEqual({ x: 960, y: 540 });

    // 3. Zoom into image box [100, 100, 300, 200] -> physical region (150, 150, 300x150) at 1:1 PNG
    const zoomRes = await client.callTool({
      name: "computer_zoom",
      arguments: { x1: 100, y1: 100, x2: 300, y2: 200 },
    });
    expect(zoomRes.isError).toBeFalsy();
    const zoomContent = zoomRes.content as Array<{ type: string; mimeType?: string }>;
    expect(zoomContent[1].mimeType).toBe("image/png");

    // 4. Click inside zoomed image at (50, 50) -> physical (150+50, 150+50) = (200, 200)
    await client.callTool({
      name: "computer_mouse",
      arguments: { action: "double_click", x: 50, y: 50 },
    });
    expect(driver.cursor).toEqual({ x: 200, y: 200 });
  });

  it("runs multi-step computer_batch and keyboard shortcuts cleanly", async () => {
    const { client, driver } = await setupTestPair();
    await client.callTool({ name: "computer_screenshot", arguments: {} });

    const res = await client.callTool({
      name: "computer_batch",
      arguments: {
        steps: [
          { action: "focus_window", title: "Notepad" },
          { action: "click", x: 200, y: 200 },
          { action: "press", key: "ctrl+a" },
          { action: "type", text: "Hello T3 Code!", pressEnter: true },
        ],
        screenshotAfter: false,
      },
    });
    expect(res.isError).toBeFalsy();

    const methods = driver.events.map((e) => e.method);
    expect(methods).toContain("focusWindow");
    expect(methods).toContain("mouseClick");
    expect(methods).toContain("keyPress");
    expect(methods).toContain("typeText");
  });

  it("enforces password-manager blocklist and failsafe corner guard", async () => {
    const { client, driver } = await setupTestPair({ failsafeCorner: true });

    // Focusing blocked 1Password window must fail
    const winRes = await client.callTool({
      name: "computer_windows",
      arguments: { action: "focus", title: "1Password" },
    });
    expect(winRes.isError).toBe(true);

    // Failsafe corner (0, 0) must block mouse input
    driver.cursor = { x: 0, y: 0 };
    const mouseRes = await client.callTool({
      name: "computer_mouse",
      arguments: { action: "left_click", x: 500, y: 500, coordSpace: "screen" },
    });
    expect(mouseRes.isError).toBe(true);
  });

  it("formats UI tree with both screen and image coordinates and redacts password fields", async () => {
    const { client } = await setupTestPair();
    await client.callTool({ name: "computer_screenshot", arguments: {} });
    const treeRes = await client.callTool({ name: "computer_ui_tree", arguments: {} });
    const text = (treeRes.content as Array<{ text: string }>)[0].text;
    expect(text).toContain('[1] Button "Save"');
    expect(text).toContain("@screen:640,415");
    expect(text).toContain("@img:427,277");
    expect(text).toContain('[REDACTED]');
    expect(text).toContain("(password)");
  });

  it("waits for visible controls without returning sensitive fields or a screenshot", async () => {
    const { client, driver } = await setupTestPair();
    const wait = async (untilText: string) => {
      const result = await client.callTool({ name: "computer_wait", arguments: { ms: 50, untilText, screenshotAfter: false } });
      expect(result.content).toHaveLength(1);
      return JSON.parse((result.content as Array<{ text: string }>)[0].text);
    };
    expect(await wait("SAVE")).toMatchObject({ matched: true, screen: { x: 640, y: 415 } });
    expect(await wait("Password")).toMatchObject({ matched: false });
    expect(driver.events).toEqual([]);
    const denied = await client.callTool({ name: "computer_ui_tree", arguments: { windowId: "202" } });
    expect(denied.isError).toBe(true);
    await client.close();
  });

  it("filters computer_windows action=list by processName, title, and windowId", async () => {
    const { client } = await setupTestPair();
    const list = async (args: Record<string, unknown>) => {
      const res = await client.callTool({
        name: "computer_windows",
        arguments: { action: "list", ...args },
      });
      expect(res.isError).toBeFalsy();
      return JSON.parse((res.content as Array<{ text: string }>)[0].text);
    };

    const all = await list({});
    expect(all.count).toBe(2);
    expect(all.totalCount).toBeUndefined();

    const byProc = await list({ processName: "notepad.exe" });
    expect(byProc.count).toBe(1);
    expect(byProc.totalCount).toBe(2);
    expect(byProc.windows[0].id).toBe("101");

    const byTitle = await list({ title: "notes.txt" });
    expect(byTitle.count).toBe(1);
    expect(byTitle.windows[0].id).toBe("101");

    const none = await list({ processName: "notepad", title: "Vault" });
    expect(none.count).toBe(0);
    expect(none.totalCount).toBe(2);
  });

  it("filters and caps computer_background inspect by roles, query, and maxControls", async () => {
    const { client, driver } = await setupTestPair();
    driver.background = async () => ({
      controls: [
        { key: "k1", role: "Button", name: "Save", actions: ["invoke"] },
        { key: "k2", role: "Edit", name: "Address Bar", value: "C:\\docs", actions: ["setValue"] },
        { key: "k3", role: "Edit", name: "Search", value: "", actions: ["setValue"] },
        { key: "k4", role: "ListItem", name: "notes.pdf", actions: ["invoke", "select"] },
      ],
      truncated: false,
    });

    const inspect = async (extra: Record<string, unknown>) => {
      const res = await client.callTool({
        name: "computer_background",
        arguments: { windowId: "101", action: "inspect", ...extra },
      });
      expect(res.isError).toBeFalsy();
      return JSON.parse((res.content as Array<{ text: string }>)[0].text);
    };

    const edits = await inspect({ roles: ["edit"] });
    expect(edits.controls).toHaveLength(2);
    expect(edits.totalControls).toBe(4);
    expect(edits.truncated).toBe(false);

    const byQuery = await inspect({ query: "docs" });
    expect(byQuery.controls).toHaveLength(1);
    expect(byQuery.controls[0].name).toBe("Address Bar");

    const capped = await inspect({ roles: ["Edit"], maxControls: 1 });
    expect(capped.controls).toHaveLength(1);
    expect(capped.totalControls).toBe(4);
    expect(capped.matchedControls).toBe(2);
    expect(capped.truncated).toBe(true);

    const bad = await client.callTool({
      name: "computer_background",
      arguments: { windowId: "101", action: "invoke", ref: "r1", query: "Save" },
    });
    expect(bad.isError).toBe(true);
  });

  it("reads and writes system clipboard", async () => {
    const { client } = await setupTestPair();
    await client.callTool({
      name: "computer_clipboard",
      arguments: { action: "set", text: "copied from T3" },
    });
    const getRes = await client.callTool({
      name: "computer_clipboard",
      arguments: { action: "get" },
    });
    const payload = JSON.parse((getRes.content as Array<{ text: string }>)[0].text);
    expect(payload.text).toBe("copied from T3");
  });

  it("pins waits, filters unrelated image coordinates and guards single and batch input", async () => {
    const { client, driver } = await setupTestPair();
    driver.windows.push({ ...driver.windows[0], id: "303", pid: 3, isFocused: false });
    const call = (name: string, args: Record<string, unknown>) =>
      client.callTool({ name: "computer_" + name, arguments: args });
    const text = (result: Awaited<ReturnType<typeof call>>) => (result.content as Array<{text: string}>)[0].text;
    const tree = vi.spyOn(driver, "getUiTree");
    await call("screenshot", { windowId: "303" });
    expect(text(await call("ui_tree", {}))).not.toContain("@img:");
    const waited = JSON.parse(text(await call("wait", { ms: 50, untilText: "Save" })));
    expect(waited.targetWindow.id).toBe("303");
    expect(tree.mock.calls.at(-1)?.[0]?.windowId).toBe("303");
    const hit = vi.fn(async () => ({ id: "101" }));
    Object.assign(driver, { windowAtPoint: hit });
    const click = { action: "click", x: 200, y: 200 };
    expect((await call("mouse", click)).structuredContent).toMatchObject({ error: { code: "window_occluded" } });
    expect((await call("batch", { steps: [click] })).isError).toBe(true);
    expect(driver.events.every(e => e.method !== "mouseClick")).toBe(true);
    hit.mockResolvedValue({ id: "303" });
    expect((await call("mouse", click)).isError).toBeFalsy();
    driver.windows[2].pid = 9;
    expect((await call("mouse", click)).isError).toBe(true);
    const explicit = JSON.parse(text(await call("wait", { ms: 50, windowId: "101" })));
    expect(explicit.targetWindow.id).toBe("101");
    await client.close();
  });

  it("scopes refs to each window and verifies without replaying on timeout or read failure", async () => {
    const { client, driver } = await setupTestPair();
    driver.windows.push({ ...driver.windows[0], id: "303", pid: 3, isFocused: false });
    const call = async (args: Record<string, unknown>) => {
      const result = await client.callTool({ name: "computer_background", arguments: args });
      expect(result.isError).toBeFalsy();
      return JSON.parse((result.content as Array<{text: string}>)[0].text);
    };
    const page = await call({ windowId: "303", action: "inspect", maxControls: 1 });
    expect(page.nextOffset).toBe(1);
    const second = await call({ windowId: "101", action: "inspect", offset: page.nextOffset, maxControls: 1 });
    expect(second.controls[0].name).toBe("Input");
    const op = { windowId: "303", action: "invoke", ref: page.controls[0].ref };
    const tree = vi.spyOn(driver, "getUiTree");
    const invalid = await client.callTool({ name: "computer_background",
      arguments: { ...op, verify: { untilText: "Save", value: "secret", absent: true } } });
    expect(invalid.isError).toBe(true);
    expect(JSON.stringify(invalid)).not.toContain("secret");
    expect(await call({ ...op, verify: { untilText: "Save" } })).toMatchObject({ dispatched: true, verified: true, timedOut: false });
    expect(tree.mock.calls[0][0]?.windowId).toBe("303");
    expect(await call({ ...op, verify: { untilText: "Password", timeoutMs: 50 } }))
      .toMatchObject({ dispatched: true, verified: false, timedOut: true, observed: null });
    tree.mockRejectedValueOnce(new Error("worker unavailable"));
    expect(await call({ ...op, verify: { untilText: "Save" } }))
      .toMatchObject({ dispatched: true, verified: false, timedOut: false, verificationError: { code: "operation_failed" } });
    expect(driver.events.filter(e => (e.args as BackgroundRequest).action === "invoke")).toHaveLength(3);
    await client.close();
  });

  it("reports the relevant control when a condition is not met", async () => {
    const { client, driver } = await setupTestPair();
    const snapshot = await driver.getUiTree();
    const base = { ...snapshot.elements[0], isEnabled: true, value: undefined };
    snapshot.elements = [
      { ...base, role: "Text", name: "Option help" },
      { ...base, role: "CheckBox", name: "Option old", toggleState: "On", isEnabled: false },
      { ...base, role: "CheckBox", name: "Option", toggleState: "Off" },
      { ...base, role: "Edit", name: "Option secret", value: "hunter2", isPassword: true },
    ];
    snapshot.truncated = true;
    vi.spyOn(driver, "getUiTree").mockResolvedValue(snapshot);
    const observed = async (args: Record<string, unknown>) => {
      const res = await client.callTool({ name: "computer_wait", arguments: { ms: 50, screenshotAfter: false, ...args } });
      expect(JSON.stringify(res)).not.toContain("hunter2");
      const out = JSON.parse((res.content as Array<{text: string}>)[0].text);
      expect(out).toMatchObject({ matched: false, scanTruncated: true });
      return out.observed;
    };
    expect(await observed({ untilText: "option", toggleState: "On" }))
      .toEqual({ name: "Option", role: "CheckBox", enabled: true, toggleState: "Off" });
    expect(await observed({ untilText: "Option old" }))
      .toEqual({ name: "Option old", role: "CheckBox", enabled: false, toggleState: "On" });
    expect(await observed({ untilText: "option", absent: true })).toMatchObject({ name: "Option help" });
    expect(await observed({ untilText: "Option secret" })).toBeNull();
    await client.close();
  });

  it("checks state on the named control and only proves absence on complete reads", async () => {
    const { client, driver } = await setupTestPair();
    const snapshot = await driver.getUiTree();
    const field = { ...snapshot.elements[0], role: "Edit", name: "Input", value: "" };
    snapshot.elements.push(field);
    snapshot.elements[0].toggleState = "Indeterminate";
    vi.spyOn(driver, "getUiTree").mockResolvedValue(snapshot);
    const wait = async (untilText: string, condition: Record<string, unknown>) => {
      const res = await client.callTool({ name: "computer_wait",
        arguments: { ms: 50, screenshotAfter: false, untilText, ...condition } });
      expect(res.isError).toBeFalsy();
      return JSON.parse((res.content as Array<{text: string}>)[0].text).matched;
    };
    expect(await wait("input", { value: "" })).toBe(true);
    expect(await wait("Save", { value: "" })).toBe(false);
    expect(await wait("Save", { toggleState: "Indeterminate" })).toBe(true);
    expect(await wait("Input", { toggleState: "On" })).toBe(false);
    field.value = "Case ";
    expect(await wait("Input", { value: "case" })).toBe(false);
    field.valueTruncated = true;
    expect(await wait("Input", { value: "Case " })).toBe(false);
    field.isEnabled = false;
    expect(await wait("Input", { absent: true })).toBe(false);
    field.isOffscreen = true;
    expect(await wait("Input", { absent: true })).toBe(true);
    snapshot.truncated = true;
    expect(await wait("Input", { absent: true })).toBe(false);
    snapshot.truncated = false;
    vi.mocked(driver.getUiTree).mockImplementationOnce(async () => {
      driver.windows = [];
      return snapshot;
    });
    const closed = await client.callTool({ name: "computer_wait",
      arguments: { ms: 50, untilText: "Input", absent: true, screenshotAfter: false } });
    expect(closed.structuredContent).toMatchObject({ error: { code: "window_unavailable" } });
    expect((await client.callTool({ name: "computer_wait", arguments: { ms: 50, value: "" } })).isError).toBe(true);
    await client.close();
  });

  it("keeps diffs scoped to complete, redacted observations", async () => {
    const { client, driver } = await setupTestPair();
    const snapshot = await driver.getUiTree();
    const tree = vi.spyOn(driver, "getUiTree").mockResolvedValue(snapshot);
    const read = async (query?: string) => {
      const result = await client.callTool({ name: "computer_ui_tree", arguments: { diff: true, query } });
      return (result.content as Array<{text: string}>)[0].text;
    };
    snapshot.elements[1].value = "hidden-secret";
    snapshot.elements[1].toggleState = "Indeterminate";
    snapshot.elements[0].toggleState = "Off";
    expect(await read()).not.toContain("hidden-secret");
    expect(await read()).toContain("Changes (+0, -0)");
    expect(await read("Save")).toContain("Full snapshot");
    snapshot.elements[0].toggleState = "On";
    const diff = await read();
    expect(diff).toContain("toggle=On");
    expect(diff).toContain("toggle=Off");
    expect(diff).not.toContain("Indeterminate");
    expect(diff).toContain("Changes (+1, -1)");
    expect(diff).not.toContain("hidden-secret");
    tree.mockResolvedValueOnce({ ...snapshot, truncated: true });
    expect(await read()).toContain("Full snapshot");
    expect(await read()).toContain("Full snapshot");
    await client.close();
  });
});
