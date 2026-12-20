import { execFile } from "node:child_process";
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

import { computeScaledDimensions } from "../coordinates.js";
import { backgroundHelper } from "./backgroundHelper.js";
import type {
  BackgroundRequest,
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
} from "../types.js";

const execFileAsync = promisify(execFile);

const MAC_KEYCODES: Record<string, number> = {
  a: 0, s: 1, d: 2, f: 3, h: 4, g: 5, z: 6, x: 7, c: 8, v: 9,
  b: 11, q: 12, w: 13, e: 14, r: 15, y: 16, t: 17,
  "1": 18, "2": 19, "3": 20, "4": 21, "6": 22, "5": 23, "=": 24, "9": 25, "7": 26,
  "-": 27, "8": 28, "0": 29, "]": 30, o: 31, u: 32, "[": 33, i: 34, p: 35,
  Enter: 36, l: 37, j: 38, "'": 39, k: 40, ";": 41, "\\": 42, ",": 43, "/": 44, n: 45, m: 46, ".": 47,
  Tab: 48, Space: 49, "`": 50, Backspace: 51, Escape: 53,
  F17: 64, F18: 79, F19: 80, F20: 90,
  F5: 96, F6: 97, F7: 98, F3: 99, F8: 100, F9: 101, F11: 103, F13: 105, F16: 106, F14: 107,
  F10: 109, F12: 111, F15: 113, Insert: 114, Home: 115, PageUp: 116, Delete: 117,
  F4: 118, End: 119, F2: 120, PageDown: 121, F1: 122,
  ArrowLeft: 123, ArrowRight: 124, ArrowDown: 125, ArrowUp: 126,
  meta: 55, shift: 56, CapsLock: 57, alt: 58, ctrl: 59,
};

async function runSwift(source: string, env: Record<string, string> = {}): Promise<string> {
  const { stdout } = await execFileAsync("swift", ["-e", source], {
    env: { ...process.env, ...env },
    maxBuffer: 16 * 1024 * 1024,
  });
  return stdout.trim();
}

export class MacOsDesktopDriver implements DesktopDriver {
  readonly platform = "macos" as const;
  readonly driverName = "macos-coregraphics";

  async getStatus(): Promise<DriverStatus> {
    const out = await runSwift(`
import Foundation
import CoreGraphics
import ApplicationServices

let axTrusted = AXIsProcessTrusted()
let screenOk = CGPreflightScreenCaptureAccess()

var displayCount: UInt32 = 0
CGGetActiveDisplayList(0, nil, &displayCount)
var activeDisplays = [CGDirectDisplayID](repeating: 0, count: Int(displayCount))
CGGetActiveDisplayList(displayCount, &activeDisplays, &displayCount)
let mainId = CGMainDisplayID()

var minX = Double.greatestFiniteMagnitude
var minY = Double.greatestFiniteMagnitude
var maxX = -Double.greatestFiniteMagnitude
var maxY = -Double.greatestFiniteMagnitude

var displays: [[String: Any]] = []
for (idx, did) in activeDisplays.enumerated() {
    let b = CGDisplayBounds(did)
    let mode = CGDisplayCopyDisplayMode(did)
    let scale = mode != nil && b.width > 0 ? Double(mode!.pixelWidth) / Double(b.width) : 1.0
    minX = min(minX, b.origin.x)
    minY = min(minY, b.origin.y)
    maxX = max(maxX, b.origin.x + b.size.width)
    maxY = max(maxY, b.origin.y + b.size.height)
    let rect: [String: Any] = ["x": Int(b.origin.x), "y": Int(b.origin.y), "width": Int(b.size.width), "height": Int(b.size.height)]
    displays.append([
        "index": idx,
        "id": String(did),
        "name": "Display \\(idx + 1)",
        "primary": did == mainId,
        "bounds": rect,
        "workArea": rect,
        "scaleFactor": (scale * 100).rounded() / 100
    ])
}

let loc = CGEvent(source: nil)?.location ?? CGPoint.zero
let payload: [String: Any] = [
    "platform": "macos",
    "driverName": "macos-coregraphics",
    "dpiAware": true,
    "virtualBounds": [
        "x": displays.isEmpty ? 0 : Int(minX),
        "y": displays.isEmpty ? 0 : Int(minY),
        "width": displays.isEmpty ? 0 : Int(maxX - minX),
        "height": displays.isEmpty ? 0 : Int(maxY - minY)
    ],
    "displays": displays,
    "cursor": ["x": Int(loc.x), "y": Int(loc.y)],
    "permissions": [
        "screenCapture": screenOk ? "granted" : "denied",
        "inputControl": axTrusted ? "granted" : "denied",
        "accessibility": axTrusted ? "granted" : "denied",
        "notes": (!axTrusted || !screenOk) ? "Grant Accessibility and Screen Recording permissions in System Settings > Privacy & Security." : "macOS CoreGraphics & Accessibility ready."
    ]
]
let data = try JSONSerialization.data(withJSONObject: payload)
print(String(data: data, encoding: .utf8)!)
`);
    const parsed = JSON.parse(out) as Omit<DriverStatus, "activeWindow">;
    const activeWindow = await this.getActiveWindow();
    return { ...parsed, activeWindow };
  }

  async getDisplays(): Promise<DisplayInfo[]> {
    return (await this.getStatus()).displays;
  }

  async getCursorPosition(): Promise<Point> {
    const out = await runSwift(`
import Foundation
import CoreGraphics
let loc = CGEvent(source: nil)?.location ?? CGPoint.zero
print("\\(Int(loc.x)),\\(Int(loc.y))")
`);
    const [x, y] = out.split(",").map((v) => Number.parseInt(v, 10));
    return { x: x || 0, y: y || 0 };
  }

  async screenshot(options: ScreenshotOptions = {}): Promise<ScreenshotResult> {
    const status = await this.getStatus();
    const format = options.format ?? "jpeg";
    const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), "t3-cua-"));
    const rawFile = path.join(tmpDir, "raw.png");
    const outFile = path.join(tmpDir, format === "png" ? "out.png" : "out.jpg");

    try {
      let originX = status.virtualBounds.x;
      let originY = status.virtualBounds.y;
      let sourceWidth = status.virtualBounds.width;
      let sourceHeight = status.virtualBounds.height;
      let displayIndex: number | null = null;
      let label = "display:0";

      const args = ["-x", "-t", "png"];
      if (options.showCursor !== false) {
        args.push("-C");
      }

      if (options.region) {
        originX = Math.round(options.region.x);
        originY = Math.round(options.region.y);
        sourceWidth = Math.round(options.region.width);
        sourceHeight = Math.round(options.region.height);
        args.push("-R", `${originX},${originY},${sourceWidth},${sourceHeight}`);
        label = `region:${originX},${originY},${sourceWidth}x${sourceHeight}`;
      } else if (options.windowId) {
        const wins = await this.listWindows();
        const win = wins.find((w) => w.id === options.windowId);
        if (!win) throw new Error(`Window not found: ${options.windowId}`);
        originX = win.bounds.x;
        originY = win.bounds.y;
        sourceWidth = win.bounds.width;
        sourceHeight = win.bounds.height;
        args.push("-l", options.windowId);
        label = `window:${win.title}`;
      } else if (typeof options.display === "number") {
        const d = status.displays[options.display];
        if (!d) throw new Error(`Display index ${options.display} out of range.`);
        originX = d.bounds.x;
        originY = d.bounds.y;
        sourceWidth = d.bounds.width;
        sourceHeight = d.bounds.height;
        displayIndex = options.display;
        label = `display:${displayIndex}`;
        args.push("-D", String(options.display + 1));
      } else {
        const primary = status.displays.find((d) => d.primary) ?? status.displays[0];
        if (primary) {
          originX = primary.bounds.x;
          originY = primary.bounds.y;
          sourceWidth = primary.bounds.width;
          sourceHeight = primary.bounds.height;
          displayIndex = primary.index;
          label = `display:${displayIndex}`;
          args.push("-D", String(primary.index + 1));
        }
      }

      args.push(rawFile);
      await execFileAsync("screencapture", args);

      const dims = computeScaledDimensions(
        sourceWidth,
        sourceHeight,
        options.maxWidth ?? 1280,
        options.maxHeight,
      );

      const sipsArgs = [
        "-z",
        String(dims.height),
        String(dims.width),
        "-s",
        "format",
        format === "png" ? "png" : "jpeg",
      ];
      if (format === "jpeg") {
        sipsArgs.push("-s", "formatOptions", String(options.quality ?? 85));
      }
      sipsArgs.push(rawFile, "--out", outFile);
      await execFileAsync("sips", sipsArgs);

      const buf = await fs.readFile(outFile);
      return {
        base64: buf.toString("base64"),
        mimeType: format === "png" ? "image/png" : "image/jpeg",
        cursor: status.cursor,
        activeWindow: status.activeWindow,
        mapping: {
          originX,
          originY,
          sourceWidth,
          sourceHeight,
          imageWidth: dims.width,
          imageHeight: dims.height,
          scaleX: dims.scaleX,
          scaleY: dims.scaleY,
          displayIndex,
          label,
          capturedAt: Date.now(),
        },
      };
    } finally {
      await fs.rm(tmpDir, { recursive: true, force: true });
    }
  }

  async mouseMove(options: MouseMoveOptions): Promise<Point> {
    await runSwift(`
import CoreGraphics
let pt = CGPoint(x: ${Math.round(options.x)}, y: ${Math.round(options.y)})
CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: pt, mouseButton: .left)?.post(tap: .cghidEventTap)
`);
    return { x: Math.round(options.x), y: Math.round(options.y) };
  }

  async mouseClick(options: MouseClickOptions): Promise<Point> {
    const pos =
      options.x !== undefined && options.y !== undefined
        ? { x: Math.round(options.x), y: Math.round(options.y) }
        : await this.getCursorPosition();
    const button = options.button ?? "left";
    const clickCount = Math.max(1, Math.min(3, options.clickCount ?? 1));
    const downType =
      button === "right" ? ".rightMouseDown" : button === "middle" ? ".otherMouseDown" : ".leftMouseDown";
    const upType =
      button === "right" ? ".rightMouseUp" : button === "middle" ? ".otherMouseUp" : ".leftMouseUp";
    const btnEnum = button === "right" ? ".right" : button === "middle" ? ".center" : ".left";

    await runSwift(`
import Foundation
import CoreGraphics
let pt = CGPoint(x: ${pos.x}, y: ${pos.y})
CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: pt, mouseButton: .left)?.post(tap: .cghidEventTap)
usleep(15000)
for i in 1...${clickCount} {
    let down = CGEvent(mouseEventSource: nil, mouseType: ${downType}, mouseCursorPosition: pt, mouseButton: ${btnEnum})
    down?.setIntegerValueField(.mouseEventClickState, value: Int64(i))
    down?.post(tap: .cghidEventTap)
    usleep(15000)
    let up = CGEvent(mouseEventSource: nil, mouseType: ${upType}, mouseCursorPosition: pt, mouseButton: ${btnEnum})
    up?.setIntegerValueField(.mouseEventClickState, value: Int64(i))
    up?.post(tap: .cghidEventTap)
    usleep(35000)
}
`);
    return pos;
  }

  async mouseDown(options: MouseButtonOptions): Promise<Point> {
    const pos =
      options.x !== undefined && options.y !== undefined
        ? { x: Math.round(options.x), y: Math.round(options.y) }
        : await this.getCursorPosition();
    const button = options.button ?? "left";
    const downType =
      button === "right" ? ".rightMouseDown" : button === "middle" ? ".otherMouseDown" : ".leftMouseDown";
    const btnEnum = button === "right" ? ".right" : button === "middle" ? ".center" : ".left";
    await runSwift(`
import CoreGraphics
let pt = CGPoint(x: ${pos.x}, y: ${pos.y})
CGEvent(mouseEventSource: nil, mouseType: ${downType}, mouseCursorPosition: pt, mouseButton: ${btnEnum})?.post(tap: .cghidEventTap)
`);
    return pos;
  }

  async mouseUp(options: MouseButtonOptions): Promise<Point> {
    const pos =
      options.x !== undefined && options.y !== undefined
        ? { x: Math.round(options.x), y: Math.round(options.y) }
        : await this.getCursorPosition();
    const button = options.button ?? "left";
    const upType =
      button === "right" ? ".rightMouseUp" : button === "middle" ? ".otherMouseUp" : ".leftMouseUp";
    const btnEnum = button === "right" ? ".right" : button === "middle" ? ".center" : ".left";
    await runSwift(`
import CoreGraphics
let pt = CGPoint(x: ${pos.x}, y: ${pos.y})
CGEvent(mouseEventSource: nil, mouseType: ${upType}, mouseCursorPosition: pt, mouseButton: ${btnEnum})?.post(tap: .cghidEventTap)
`);
    return pos;
  }

  async mouseDrag(options: MouseDragOptions): Promise<Point> {
    const steps = Math.max(5, Math.min(60, options.steps ?? 20));
    const stepDelayUs = Math.max(3000, Math.round(((options.durationMs ?? 250) * 1000) / steps));
    await runSwift(`
import Foundation
import CoreGraphics
let start = CGPoint(x: ${Math.round(options.fromX)}, y: ${Math.round(options.fromY)})
let end = CGPoint(x: ${Math.round(options.toX)}, y: ${Math.round(options.toY)})
CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: start, mouseButton: .left)?.post(tap: .cghidEventTap)
usleep(20000)
CGEvent(mouseEventSource: nil, mouseType: .leftMouseDown, mouseCursorPosition: start, mouseButton: .left)?.post(tap: .cghidEventTap)
usleep(30000)
for i in 1...${steps} {
    let t = Double(i) / Double(${steps})
    let pt = CGPoint(x: start.x + (end.x - start.x) * t, y: start.y + (end.y - start.y) * t)
    CGEvent(mouseEventSource: nil, mouseType: .leftMouseDragged, mouseCursorPosition: pt, mouseButton: .left)?.post(tap: .cghidEventTap)
    usleep(${stepDelayUs})
}
CGEvent(mouseEventSource: nil, mouseType: .leftMouseUp, mouseCursorPosition: end, mouseButton: .left)?.post(tap: .cghidEventTap)
`);
    return { x: Math.round(options.toX), y: Math.round(options.toY) };
  }

  async mouseScroll(options: MouseScrollOptions): Promise<Point> {
    if (options.x !== undefined && options.y !== undefined) {
      await this.mouseMove({ x: options.x, y: options.y });
    }
    const dy = Math.round(-(options.deltaY ?? 0) / 40);
    const dx = Math.round(-(options.deltaX ?? 0) / 40);
    await runSwift(`
import CoreGraphics
CGEvent(scrollWheelEvent2Source: nil, units: .line, wheelCount: 2, wheel1: Int32(${dy}), wheel2: Int32(${dx}), wheel3: 0)?.post(tap: .cghidEventTap)
`);
    return this.getCursorPosition();
  }

  async typeText(options: TypeTextOptions): Promise<void> {
    await runSwift(
      `
import Foundation
import CoreGraphics
let text = ProcessInfo.processInfo.environment["T3_CUA_TEXT"] ?? ""
for scalar in text.utf16 {
    var code = scalar
    let down = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: true)
    down?.keyboardSetUnicodeString(stringLength: 1, unicodeString: &code)
    down?.post(tap: .cghidEventTap)
    let up = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: false)
    up?.keyboardSetUnicodeString(stringLength: 1, unicodeString: &code)
    up?.post(tap: .cghidEventTap)
}
`,
      { T3_CUA_TEXT: options.text },
    );
    if (options.pressEnter) {
      await this.keyPress({ key: "Enter" });
    }
  }

  async keyPress(options: KeyPressOptions): Promise<void> {
    const code = MAC_KEYCODES[options.key] ?? MAC_KEYCODES[options.key.toLowerCase()];
    if (code === undefined) {
      throw new Error(`Unsupported macOS key name: "${options.key}"`);
    }
    const flagExprs: string[] = [];
    for (const mod of options.modifiers ?? []) {
      if (mod === "meta") flagExprs.push(".maskCommand");
      if (mod === "ctrl") flagExprs.push(".maskControl");
      if (mod === "alt") flagExprs.push(".maskAlternate");
      if (mod === "shift") flagExprs.push(".maskShift");
    }
    const flags = flagExprs.length > 0 ? `[${flagExprs.join(", ")}]` : "[]";
    const repeat = Math.max(1, Math.min(100, options.repeat ?? 1));
    await runSwift(`
import Foundation
import CoreGraphics
let flags: CGEventFlags = ${flags}
for _ in 0..<${repeat} {
    let down = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(${code}), keyDown: true)
    down?.flags = flags
    down?.post(tap: .cghidEventTap)
    usleep(12000)
    let up = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(${code}), keyDown: false)
    up?.flags = flags
    up?.post(tap: .cghidEventTap)
    usleep(20000)
}
`);
  }

  async keyDown(key: string): Promise<void> {
    const code = MAC_KEYCODES[key] ?? MAC_KEYCODES[key.toLowerCase()];
    if (code === undefined) throw new Error(`Unsupported macOS key name: "${key}"`);
    await runSwift(`
import CoreGraphics
CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(${code}), keyDown: true)?.post(tap: .cghidEventTap)
`);
  }

  async keyUp(key: string): Promise<void> {
    const code = MAC_KEYCODES[key] ?? MAC_KEYCODES[key.toLowerCase()];
    if (code === undefined) throw new Error(`Unsupported macOS key name: "${key}"`);
    await runSwift(`
import CoreGraphics
CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(${code}), keyDown: false)?.post(tap: .cghidEventTap)
`);
  }

  async keyHold(options: KeyHoldOptions): Promise<void> {
    await this.keyDown(options.key);
    try {
      await new Promise((r) => setTimeout(r, Math.max(10, Math.min(10_000, options.durationMs))));
    } finally {
      await this.keyUp(options.key);
    }
  }

  async windowAtPoint(point: Point) {
    // CGWindowList is front-to-back. Include floating windows and menus.
    const id = await runSwift(`
import Foundation
import CoreGraphics
let point = CGPoint(x: ${Math.round(point.x)}, y: ${Math.round(point.y)})
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
for w in list {
    guard let b = w[kCGWindowBounds as String] as? [String: Any],
          let rect = CGRect(dictionaryRepresentation: b as CFDictionary),
          rect.contains(point) else { continue }
    print(w[kCGWindowNumber as String] as? Int ?? 0)
    break
}
`);
    return { id: id.trim() || null };
  }

  async listWindows(): Promise<WindowInfo[]> {
    const out = await runSwift(`
import Foundation
import CoreGraphics
import AppKit

let frontPid = NSWorkspace.shared.frontmostApplication?.processIdentifier ?? -1
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
var result: [[String: Any]] = []
for w in list {
    let layer = w[kCGWindowLayer as String] as? Int ?? 0
    if layer != 0 { continue }
    let owner = w[kCGWindowOwnerName as String] as? String ?? ""
    let title = w[kCGWindowName as String] as? String ?? ""
    if owner.isEmpty && title.isEmpty { continue }
    let pid = w[kCGWindowOwnerPID as String] as? Int32 ?? 0
    let wid = w[kCGWindowNumber as String] as? Int ?? 0
    let b = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
    result.append([
        "id": String(wid),
        "pid": Int(pid),
        "processName": owner,
        "title": title.isEmpty ? owner : title,
        "bounds": [
            "x": Int(b["X"] as? Double ?? 0),
            "y": Int(b["Y"] as? Double ?? 0),
            "width": Int(b["Width"] as? Double ?? 0),
            "height": Int(b["Height"] as? Double ?? 0)
        ],
        "isMinimized": false,
        "isFocused": pid == frontPid
    ])
}
let data = try JSONSerialization.data(withJSONObject: result)
print(String(data: data, encoding: .utf8)!)
`);
    return JSON.parse(out) as WindowInfo[];
  }

  async getActiveWindow(): Promise<WindowInfo | null> {
    const wins = await this.listWindows();
    return wins.find((w) => w.isFocused) ?? wins[0] ?? null;
  }

  async focusWindow(id: string): Promise<WindowInfo | null> {
    const wins = await this.listWindows();
    const target = wins.find((w) => w.id === id);
    if (!target) throw new Error(`Window not found: ${id}`);
    await execFileAsync("osascript", [
      "-e",
      `tell application "System Events" to set frontmost of first process whose unix id is ${target.pid} to true`,
    ]);
    return this.getActiveWindow();
  }

  async minimizeWindow(id: string): Promise<void> {
    const wins = await this.listWindows();
    const target = wins.find((w) => w.id === id);
    if (!target) throw new Error(`Window not found: ${id}`);
    await execFileAsync("osascript", [
      "-e",
      `tell application "System Events" to tell (first process whose unix id is ${target.pid}) to set value of attribute "AXMinimized" of window 1 to true`,
    ]);
  }

  async maximizeWindow(id: string): Promise<void> {
    await this.focusWindow(id);
    await this.keyPress({ key: "f", modifiers: ["ctrl", "meta"] });
  }

  async restoreWindow(id: string): Promise<void> {
    await this.focusWindow(id);
  }

  async resizeWindow(options: WindowResizeOptions): Promise<void> {
    const wins = await this.listWindows();
    const target = wins.find((w) => w.id === options.id);
    if (!target) throw new Error(`Window not found: ${options.id}`);
    const x = options.x ?? target.bounds.x;
    const y = options.y ?? target.bounds.y;
    const w = options.width ?? target.bounds.width;
    const h = options.height ?? target.bounds.height;
    await execFileAsync("osascript", [
      "-e",
      `tell application "System Events" to tell (first process whose unix id is ${target.pid}) to tell window 1
        set position to {${x}, ${y}}
        set size to {${w}, ${h}}
      end tell`,
    ]);
  }

  async closeWindow(id: string): Promise<void> {
    await this.focusWindow(id);
    await this.keyPress({ key: "w", modifiers: ["meta"] });
  }

  async launchApp(options: LaunchAppOptions): Promise<{ pid: number | null; target: string }> {
    const args = ["-a", options.target];
    if (options.args && options.args.length > 0) {
      args.push("--args", ...options.args);
    }
    await execFileAsync("open", args);
    return { pid: null, target: options.target };
  }

  async getUiTree(options: UiTreeOptions = {}): Promise<UiTreeResult> {
    const window = (await this.listWindows()).find(w => options.windowId
      ? w.id === options.windowId : w.isFocused);
    if (!window) throw new Error("No visible window for accessibility inspection.");
    return backgroundHelper("macos", { ...options, action: "tree", window });
  }

  background(request: BackgroundRequest) {
    return backgroundHelper("macos", request);
  }

  async getClipboard(): Promise<string> {
    const { stdout } = await execFileAsync("pbpaste");
    return stdout;
  }

  async setClipboard(text: string): Promise<void> {
    await runSwift(
      `
import AppKit
let pb = NSPasteboard.general
pb.clearContents()
pb.setString(ProcessInfo.processInfo.environment["T3_CUA_CLIP"] ?? "", forType: .string)
`,
      { T3_CUA_CLIP: text },
    );
  }

  async dispose(): Promise<void> {
    // Stateless subprocesses; nothing persistent to clean up.
  }
}
