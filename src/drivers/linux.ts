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

const XDO_KEYS: Record<string, string> = {
  Enter: "Return",
  Escape: "Escape",
  Tab: "Tab",
  Space: "space",
  Backspace: "BackSpace",
  Delete: "Delete",
  Insert: "Insert",
  Home: "Home",
  End: "End",
  PageUp: "Prior",
  PageDown: "Next",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  ctrl: "Control_L",
  shift: "Shift_L",
  alt: "Alt_L",
  meta: "Super_L",
};

function mapXdoKey(key: string): string {
  return XDO_KEYS[key] ?? key;
}

function mapButton(button: "left" | "right" | "middle" = "left"): string {
  if (button === "middle") return "2";
  if (button === "right") return "3";
  return "1";
}

async function hasBinary(name: string): Promise<boolean> {
  try {
    await execFileAsync("which", [name]);
    return true;
  } catch {
    return false;
  }
}

export class LinuxDesktopDriver implements DesktopDriver {
  readonly platform = "linux" as const;
  readonly driverName = process.env.WAYLAND_DISPLAY ? "linux-wayland" : "linux-x11-xdotool";

  private async ensureTool(name: string, installHint: string): Promise<void> {
    if (!(await hasBinary(name))) {
      throw new Error(`Required Linux tool "${name}" is not installed. ${installHint}`);
    }
  }

  async getDisplays(): Promise<DisplayInfo[]> {
    try {
      const { stdout } = await execFileAsync("xrandr", ["--query"]);
      const displays: DisplayInfo[] = [];
      const regex = /^(\S+)\s+connected\s+(primary\s+)?(\d+)x(\d+)\+(-?\d+)\+(-?\d+)/gm;
      let match: RegExpExecArray | null;
      let idx = 0;
      while ((match = regex.exec(stdout)) !== null) {
        const bounds = {
          x: Number.parseInt(match[5], 10),
          y: Number.parseInt(match[6], 10),
          width: Number.parseInt(match[3], 10),
          height: Number.parseInt(match[4], 10),
        };
        displays.push({
          index: idx++,
          id: match[1],
          name: match[1],
          primary: Boolean(match[2]),
          bounds,
          workArea: bounds,
          scaleFactor: 1,
        });
      }
      if (displays.length > 0) return displays;
    } catch {
      // Fallback below
    }

    return [
      {
        index: 0,
        id: "default",
        name: "Default Display",
        primary: true,
        bounds: { x: 0, y: 0, width: 1920, height: 1080 },
        workArea: { x: 0, y: 0, width: 1920, height: 1080 },
        scaleFactor: 1,
      },
    ];
  }

  async getCursorPosition(): Promise<Point> {
    await this.ensureTool("xdotool", "Install via: sudo apt install xdotool");
    const { stdout } = await execFileAsync("xdotool", ["getmouselocation", "--shell"]);
    const x = Number.parseInt(/X=(\d+)/.exec(stdout)?.[1] ?? "0", 10);
    const y = Number.parseInt(/Y=(\d+)/.exec(stdout)?.[1] ?? "0", 10);
    return { x, y };
  }

  async getStatus(): Promise<DriverStatus> {
    const displays = await this.getDisplays();
    const minX = Math.min(...displays.map((d) => d.bounds.x));
    const minY = Math.min(...displays.map((d) => d.bounds.y));
    const maxX = Math.max(...displays.map((d) => d.bounds.x + d.bounds.width));
    const maxY = Math.max(...displays.map((d) => d.bounds.y + d.bounds.height));
    const hasXdo = await hasBinary("xdotool");
    const hasCap = (await hasBinary("scrot")) || (await hasBinary("grim")) || (await hasBinary("import"));
    const cursor = hasXdo ? await this.getCursorPosition() : { x: 0, y: 0 };
    const activeWindow = hasXdo ? await this.getActiveWindow() : null;

    return {
      platform: "linux",
      driverName: this.driverName,
      dpiAware: true,
      virtualBounds: { x: minX, y: minY, width: maxX - minX, height: maxY - minY },
      displays,
      cursor,
      activeWindow,
      permissions: {
        screenCapture: hasCap ? "granted" : "denied",
        inputControl: hasXdo ? "granted" : "denied",
        accessibility: "unknown",
        notes:
          hasXdo && hasCap
            ? "Linux desktop driver ready."
            : "Install xdotool, scrot (or grim on Wayland), wmctrl, and xclip for full Linux computer use.",
      },
    };
  }

  async screenshot(options: ScreenshotOptions = {}): Promise<ScreenshotResult> {
    const status = await this.getStatus();
    const format = options.format ?? "jpeg";
    const tmpDir = await fs.mkdtemp(path.join(os.tmpdir(), "t3-cua-"));
    const rawFile = path.join(tmpDir, "raw.png");
    const outFile = path.join(tmpDir, format === "png" ? "out.png" : "out.jpg");

    try {
      const targetDisplay =
        typeof options.display === "number"
          ? status.displays[options.display]
          : status.displays.find((d) => d.primary) ?? status.displays[0];
      const rect = options.region ?? targetDisplay?.bounds ?? status.virtualBounds;

      if (await hasBinary("grim")) {
        await execFileAsync("grim", [
          "-g",
          `${rect.x},${rect.y} ${rect.width}x${rect.height}`,
          rawFile,
        ]);
      } else if (await hasBinary("scrot")) {
        await execFileAsync("scrot", [
          "-a",
          `${rect.x},${rect.y},${rect.width},${rect.height}`,
          rawFile,
        ]);
      } else if (await hasBinary("import")) {
        await execFileAsync("import", [
          "-window",
          "root",
          "-crop",
          `${rect.width}x${rect.height}+${rect.x}+${rect.y}`,
          rawFile,
        ]);
      } else {
        throw new Error(
          "No Linux screenshot tool found. Install scrot (X11), grim (Wayland), or imagemagick.",
        );
      }

      const dims = computeScaledDimensions(
        rect.width,
        rect.height,
        options.maxWidth ?? 1280,
        options.maxHeight,
      );

      let finalFile = rawFile;
      let mimeType: "image/jpeg" | "image/png" = "image/png";
      if (await hasBinary("convert")) {
        const args = [rawFile, "-resize", `${dims.width}x${dims.height}!`];
        if (format === "jpeg") {
          args.push("-quality", String(options.quality ?? 85));
          mimeType = "image/jpeg";
        }
        args.push(outFile);
        await execFileAsync("convert", args);
        finalFile = outFile;
      }

      const buf = await fs.readFile(finalFile);
      return {
        base64: buf.toString("base64"),
        mimeType,
        cursor: status.cursor,
        activeWindow: status.activeWindow,
        mapping: {
          originX: rect.x,
          originY: rect.y,
          sourceWidth: rect.width,
          sourceHeight: rect.height,
          imageWidth: finalFile === outFile ? dims.width : rect.width,
          imageHeight: finalFile === outFile ? dims.height : rect.height,
          scaleX: finalFile === outFile ? dims.scaleX : 1,
          scaleY: finalFile === outFile ? dims.scaleY : 1,
          displayIndex: typeof options.display === "number" ? options.display : 0,
          label: options.region ? "region" : "display",
          capturedAt: Date.now(),
        },
      };
    } finally {
      await fs.rm(tmpDir, { recursive: true, force: true });
    }
  }

  async mouseMove(options: MouseMoveOptions): Promise<Point> {
    await this.ensureTool("xdotool", "Install via: sudo apt install xdotool");
    await execFileAsync("xdotool", ["mousemove", "--sync", String(Math.round(options.x)), String(Math.round(options.y))]);
    return { x: Math.round(options.x), y: Math.round(options.y) };
  }

  async mouseClick(options: MouseClickOptions): Promise<Point> {
    await this.ensureTool("xdotool", "Install via: sudo apt install xdotool");
    if (options.x !== undefined && options.y !== undefined) {
      await this.mouseMove({ x: options.x, y: options.y });
    }
    const repeat = Math.max(1, Math.min(3, options.clickCount ?? 1));
    await execFileAsync("xdotool", ["click", "--repeat", String(repeat), mapButton(options.button)]);
    return this.getCursorPosition();
  }

  async mouseDown(options: MouseButtonOptions): Promise<Point> {
    await this.ensureTool("xdotool", "Install via: sudo apt install xdotool");
    if (options.x !== undefined && options.y !== undefined) {
      await this.mouseMove({ x: options.x, y: options.y });
    }
    await execFileAsync("xdotool", ["mousedown", mapButton(options.button)]);
    return this.getCursorPosition();
  }

  async mouseUp(options: MouseButtonOptions): Promise<Point> {
    await this.ensureTool("xdotool", "Install via: sudo apt install xdotool");
    if (options.x !== undefined && options.y !== undefined) {
      await this.mouseMove({ x: options.x, y: options.y });
    }
    await execFileAsync("xdotool", ["mouseup", mapButton(options.button)]);
    return this.getCursorPosition();
  }

  async mouseDrag(options: MouseDragOptions): Promise<Point> {
    await this.ensureTool("xdotool", "Install via: sudo apt install xdotool");
    const btn = mapButton(options.button);
    await execFileAsync("xdotool", [
      "mousemove", "--sync", String(Math.round(options.fromX)), String(Math.round(options.fromY)),
      "mousedown", btn,
      "mousemove", "--sync", String(Math.round(options.toX)), String(Math.round(options.toY)),
      "mouseup", btn,
    ]);
    return { x: Math.round(options.toX), y: Math.round(options.toY) };
  }

  async mouseScroll(options: MouseScrollOptions): Promise<Point> {
    await this.ensureTool("xdotool", "Install via: sudo apt install xdotool");
    if (options.x !== undefined && options.y !== undefined) {
      await this.mouseMove({ x: options.x, y: options.y });
    }
    const dy = options.deltaY ?? 0;
    if (dy !== 0) {
      const btn = dy > 0 ? "5" : "4";
      const ticks = Math.max(1, Math.round(Math.abs(dy) / 120));
      await execFileAsync("xdotool", ["click", "--repeat", String(ticks), btn]);
    }
    const dx = options.deltaX ?? 0;
    if (dx !== 0) {
      const btn = dx > 0 ? "7" : "6";
      const ticks = Math.max(1, Math.round(Math.abs(dx) / 120));
      await execFileAsync("xdotool", ["click", "--repeat", String(ticks), btn]);
    }
    return this.getCursorPosition();
  }

  async typeText(options: TypeTextOptions): Promise<void> {
    await this.ensureTool("xdotool", "Install via: sudo apt install xdotool");
    await execFileAsync("xdotool", [
      "type",
      "--delay",
      String(options.delayMs ?? 5),
      "--clearmodifiers",
      options.text,
    ]);
    if (options.pressEnter) {
      await execFileAsync("xdotool", ["key", "Return"]);
    }
  }

  async keyPress(options: KeyPressOptions): Promise<void> {
    await this.ensureTool("xdotool", "Install via: sudo apt install xdotool");
    const parts = [...(options.modifiers ?? []).map(mapXdoKey), mapXdoKey(options.key)];
    const repeat = Math.max(1, Math.min(100, options.repeat ?? 1));
    await execFileAsync("xdotool", ["key", "--repeat", String(repeat), parts.join("+")]);
  }

  async keyDown(key: string): Promise<void> {
    await this.ensureTool("xdotool", "Install via: sudo apt install xdotool");
    await execFileAsync("xdotool", ["keydown", mapXdoKey(key)]);
  }

  async keyUp(key: string): Promise<void> {
    await this.ensureTool("xdotool", "Install via: sudo apt install xdotool");
    await execFileAsync("xdotool", ["keyup", mapXdoKey(key)]);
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
    // wmctrl does not promise stacking order. Reject ambiguous overlaps.
    const hits = (await this.listWindows()).filter(({ bounds: b }) =>
      point.x >= b.x && point.x < b.x + b.width && point.y >= b.y && point.y < b.y + b.height);
    return { id: hits.length === 1 && hits[0].isFocused ? hits[0].id : null };
  }

  async listWindows(): Promise<WindowInfo[]> {
    if (!(await hasBinary("wmctrl"))) return [];
    const { stdout } = await execFileAsync("wmctrl", ["-lpG"]);
    const active = await this.getActiveWindow();
    const windows: WindowInfo[] = [];
    for (const line of stdout.split("\n")) {
      const m = /^(\S+)\s+(-?\d+)\s+(\d+)\s+(-?\d+)\s+(-?\d+)\s+(\d+)\s+(\d+)\s+\S+\s+(.*)$/.exec(line.trim());
      if (!m) continue;
      const pid = Number.parseInt(m[3], 10);
      const exe = await fs.readlink("/proc/" + pid + "/exe").catch(() => "");
      windows.push({
        id: m[1],
        pid,
        processName: path.basename(exe),
        title: m[8],
        bounds: {
          x: Number.parseInt(m[4], 10),
          y: Number.parseInt(m[5], 10),
          width: Number.parseInt(m[6], 10),
          height: Number.parseInt(m[7], 10),
        },
        isMinimized: false,
        isFocused: Number(active?.id) === Number(m[1]),
      });
    }
    return windows;
  }

  async getActiveWindow(): Promise<WindowInfo | null> {
    try {
      const { stdout: idOut } = await execFileAsync("xdotool", ["getactivewindow"]);
      const id = idOut.trim();
      const owner = await execFileAsync("xdotool", ["getwindowpid", id]).catch(() => undefined);
      const pid = Number(owner?.stdout.trim() || 0);
      const exe = pid ? await fs.readlink("/proc/" + pid + "/exe").catch(() => "") : "";
      const { stdout: titleOut } = await execFileAsync("xdotool", ["getwindowname", id]);
      return {
        id,
        pid,
        processName: path.basename(exe),
        title: titleOut.trim(),
        bounds: { x: 0, y: 0, width: 0, height: 0 },
        isMinimized: false,
        isFocused: true,
      };
    } catch {
      return null;
    }
  }

  async focusWindow(id: string): Promise<WindowInfo | null> {
    await this.ensureTool("xdotool", "Install via: sudo apt install xdotool");
    await execFileAsync("xdotool", ["windowactivate", "--sync", id]);
    return this.getActiveWindow();
  }

  async minimizeWindow(id: string): Promise<void> {
    await this.ensureTool("xdotool", "Install via: sudo apt install xdotool");
    await execFileAsync("xdotool", ["windowminimize", id]);
  }

  async maximizeWindow(id: string): Promise<void> {
    await this.ensureTool("wmctrl", "Install via: sudo apt install wmctrl");
    await execFileAsync("wmctrl", ["-ir", id, "-b", "add,maximized_vert,maximized_horz"]);
  }

  async restoreWindow(id: string): Promise<void> {
    await this.ensureTool("wmctrl", "Install via: sudo apt install wmctrl");
    await execFileAsync("wmctrl", ["-ir", id, "-b", "remove,maximized_vert,maximized_horz"]);
  }

  async resizeWindow(options: WindowResizeOptions): Promise<void> {
    await this.ensureTool("wmctrl", "Install via: sudo apt install wmctrl");
    const spec = `0,${options.x ?? -1},${options.y ?? -1},${options.width ?? -1},${options.height ?? -1}`;
    await execFileAsync("wmctrl", ["-ir", options.id, "-e", spec]);
  }

  async closeWindow(id: string): Promise<void> {
    await this.ensureTool("wmctrl", "Install via: sudo apt install wmctrl");
    await execFileAsync("wmctrl", ["-ic", id]);
  }

  async launchApp(options: LaunchAppOptions): Promise<{ pid: number | null; target: string }> {
    const child = execFile(options.target, options.args ?? []);
    child.unref();
    return { pid: child.pid ?? null, target: options.target };
  }

  async getUiTree(options: UiTreeOptions = {}): Promise<UiTreeResult> {
    if (process.env.WAYLAND_DISPLAY) throw new Error("AT-SPI inspection requires an X11 session.");
    const window = (await this.listWindows()).find(w => options.windowId
      ? Number(w.id) === Number(options.windowId) : w.isFocused);
    if (!window?.processName) throw new Error("No visible window with a verified X11 process.");
    const tree = await backgroundHelper("linux", { ...options, action: "tree", window });
    // xdotool uses decimal IDs while wmctrl lists the same XIDs in hex.
    if (tree.window && options.windowId) tree.window.id = options.windowId;
    return tree;
  }

  async background(request: BackgroundRequest) {
    if (process.env.WAYLAND_DISPLAY) throw new Error("Background control needs an X11 session on Linux.");
    if (!request.window.processName) throw new Error("Cannot verify the X11 window process.");
    return backgroundHelper("linux", request);
  }

  async getClipboard(): Promise<string> {
    if (await hasBinary("wl-paste")) {
      return (await execFileAsync("wl-paste")).stdout;
    }
    await this.ensureTool("xclip", "Install via: sudo apt install xclip");
    return (await execFileAsync("xclip", ["-selection", "clipboard", "-o"])).stdout;
  }

  async setClipboard(text: string): Promise<void> {
    const bin = (await hasBinary("wl-copy")) ? "wl-copy" : "xclip";
    const args = bin === "wl-copy" ? [] : ["-selection", "clipboard", "-i"];
    await new Promise<void>((resolve, reject) => {
      const child = execFile(bin, args, (err) => (err ? reject(err) : resolve()));
      child.stdin?.end(text);
    });
  }

  async dispose(): Promise<void> {
    // Nothing persistent to clean up.
  }
}
