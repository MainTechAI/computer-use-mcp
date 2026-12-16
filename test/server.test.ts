import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";
import { describe, expect, it } from "vitest";

import { DEFAULT_POLICY, type SafetyPolicyConfig } from "../src/policy.js";
import { createComputerUseServer } from "../src/server.js";
import type {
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

  async getUiTree(_options?: UiTreeOptions): Promise<UiTreeResult> {
    return {
      window: this.windows[0],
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
  it("exposes all 10 computer_* tools", async () => {
    const { client } = await setupTestPair();
    const { tools } = await client.listTools();
    const names = tools.map((t) => t.name).sort();
    expect(names).toEqual([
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
});
