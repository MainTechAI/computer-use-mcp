import { spawn, type ChildProcessWithoutNullStreams } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import readline from "node:readline";
import { fileURLToPath } from "node:url";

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
} from "../types.js";

interface PendingRequest {
  resolve: (value: unknown) => void;
  reject: (err: Error) => void;
  timer: NodeJS.Timeout;
}

interface WorkerResponse {
  id?: number;
  ok?: boolean;
  ready?: boolean;
  dpiAware?: boolean;
  result?: unknown;
  error?: string;
}

function asArray<T>(value: unknown): T[] {
  if (Array.isArray(value)) return value as T[];
  if (value === null || value === undefined) return [];
  return [value as T];
}

function locateWorkerScript(): string {
  const thisDir = path.dirname(fileURLToPath(import.meta.url));
  const candidates = [
    path.resolve(thisDir, "../../native/windows/worker.ps1"),
    path.resolve(thisDir, "../../../native/windows/worker.ps1"),
    path.resolve(process.cwd(), "native/windows/worker.ps1"),
  ];
  for (const candidate of candidates) {
    if (fs.existsSync(candidate)) {
      return candidate;
    }
  }
  throw new Error(
    `Could not locate native Windows worker script (worker.ps1). Checked: ${candidates.join(", ")}`,
  );
}

export class WindowsDesktopDriver implements DesktopDriver {
  readonly platform = "windows" as const;
  readonly driverName = "windows-win32-uia";

  private child: ChildProcessWithoutNullStreams | null = null;
  private startPromise: Promise<void> | null = null;
  private nextId = 1;
  private readonly pending = new Map<number, PendingRequest>();
  private stderrBuffer = "";
  private disposed = false;

  private async ensureStarted(): Promise<void> {
    if (this.disposed) {
      throw new Error("WindowsDesktopDriver has been disposed.");
    }
    if (this.child && !this.child.killed && this.child.exitCode === null && this.startPromise) {
      return this.startPromise;
    }

    const scriptPath = locateWorkerScript();
    this.stderrBuffer = "";

    this.startPromise = new Promise<void>((resolve, reject) => {
      const child = spawn(
        "powershell.exe",
        [
          "-NoLogo",
          "-NoProfile",
          "-NonInteractive",
          "-STA",
          "-ExecutionPolicy",
          "Bypass",
          "-File",
          scriptPath,
        ],
        {
          stdio: ["pipe", "pipe", "pipe"],
          windowsHide: true,
        },
      );

      this.child = child;
      let settledReady = false;

      const readyTimer = setTimeout(() => {
        if (!settledReady) {
          settledReady = true;
          this.cleanupChild();
          reject(
            new Error(
              `Timed out waiting for native Windows worker startup. stderr: ${this.stderrBuffer.trim()}`,
            ),
          );
        }
      }, 25_000);

      child.stderr.on("data", (chunk: Buffer) => {
        this.stderrBuffer += chunk.toString("utf8");
        if (this.stderrBuffer.length > 8192) {
          this.stderrBuffer = this.stderrBuffer.slice(-8192);
        }
      });

      const rl = readline.createInterface({ input: child.stdout, crlfDelay: Infinity });
      rl.on("line", (line) => {
        const trimmed = line.trim();
        if (!trimmed) return;

        let msg: WorkerResponse;
        try {
          msg = JSON.parse(trimmed) as WorkerResponse;
        } catch {
          return;
        }

        if (!settledReady && msg.ready) {
          settledReady = true;
          clearTimeout(readyTimer);
          resolve();
          return;
        }

        if (typeof msg.id === "number") {
          const req = this.pending.get(msg.id);
          if (!req) return;
          this.pending.delete(msg.id);
          clearTimeout(req.timer);
          if (msg.ok) {
            req.resolve(msg.result);
          } else {
            req.reject(new Error(msg.error || "Unknown Windows native worker error"));
          }
        }
      });

      child.on("error", (err) => {
        if (!settledReady) {
          settledReady = true;
          clearTimeout(readyTimer);
          reject(new Error(`Failed to spawn powershell.exe native worker: ${err.message}`));
        }
        this.failAllPending(new Error(`Windows native worker error: ${err.message}`));
        this.child = null;
        this.startPromise = null;
      });

      child.on("exit", (code, signal) => {
        const detail = this.stderrBuffer.trim();
        const reason = `Windows native worker exited (code=${code}, signal=${signal})${detail ? `: ${detail}` : ""}`;
        if (!settledReady) {
          settledReady = true;
          clearTimeout(readyTimer);
          reject(new Error(reason));
        }
        this.failAllPending(new Error(reason));
        this.child = null;
        this.startPromise = null;
      });
    });

    return this.startPromise;
  }

  private failAllPending(err: Error): void {
    for (const [id, req] of this.pending.entries()) {
      clearTimeout(req.timer);
      req.reject(err);
      this.pending.delete(id);
    }
  }

  private cleanupChild(): void {
    if (this.child && !this.child.killed) {
      try {
        this.child.stdin.end();
      } catch {
        // ignore
      }
      try {
        this.child.kill();
      } catch {
        // ignore
      }
    }
    this.child = null;
    this.startPromise = null;
  }

  private async call<T>(method: string, params: Record<string, unknown> = {}, timeoutMs = 30_000): Promise<T> {
    await this.ensureStarted();
    const child = this.child;
    if (!child || child.killed || child.exitCode !== null) {
      throw new Error("Windows native worker is not running.");
    }

    const id = this.nextId++;
    const payload = JSON.stringify({ id, method, params }) + "\n";

    return new Promise<T>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`Windows native worker timed out on "${method}" after ${timeoutMs}ms.`));
      }, timeoutMs);

      this.pending.set(id, {
        resolve: resolve as (value: unknown) => void,
        reject,
        timer,
      });

      child.stdin.write(payload, "utf8", (err) => {
        if (err) {
          const entry = this.pending.get(id);
          if (entry) {
            clearTimeout(entry.timer);
            this.pending.delete(id);
          }
          reject(new Error(`Failed to send "${method}" to Windows native worker: ${err.message}`));
        }
      });
    });
  }

  async getStatus(): Promise<DriverStatus> {
    const raw = await this.call<DriverStatus & { displays: unknown }>("getStatus");
    return {
      ...raw,
      displays: asArray<DisplayInfo>(raw.displays),
    };
  }

  async getDisplays(): Promise<DisplayInfo[]> {
    const raw = await this.call<{ displays: unknown }>("getDisplays");
    return asArray<DisplayInfo>(raw.displays);
  }

  async getCursorPosition(): Promise<Point> {
    return this.call<Point>("getCursorPosition");
  }

  windowAtPoint(point: Point) {
    return this.call<{ id: string }>("windowAtPoint", { ...point });
  }

  async screenshot(options: ScreenshotOptions = {}): Promise<ScreenshotResult> {
    return this.call<ScreenshotResult>("screenshot", { ...options }, 30_000);
  }

  async mouseMove(options: MouseMoveOptions): Promise<Point> {
    return this.call<Point>("mouseMove", { ...options });
  }

  async mouseClick(options: MouseClickOptions): Promise<Point> {
    return this.call<Point>("mouseClick", { ...options });
  }

  async mouseDown(options: MouseButtonOptions): Promise<Point> {
    return this.call<Point>("mouseDown", { ...options });
  }

  async mouseUp(options: MouseButtonOptions): Promise<Point> {
    return this.call<Point>("mouseUp", { ...options });
  }

  async mouseDrag(options: MouseDragOptions): Promise<Point> {
    return this.call<Point>("mouseDrag", { ...options });
  }

  async mouseScroll(options: MouseScrollOptions): Promise<Point> {
    return this.call<Point>("mouseScroll", { ...options });
  }

  async typeText(options: TypeTextOptions): Promise<void> {
    await this.call("typeText", { ...options });
  }

  async keyPress(options: KeyPressOptions): Promise<void> {
    await this.call("keyPress", { ...options });
  }

  async keyDown(key: string): Promise<void> {
    await this.call("keyDown", { key });
  }

  async keyUp(key: string): Promise<void> {
    await this.call("keyUp", { key });
  }

  async keyHold(options: KeyHoldOptions): Promise<void> {
    await this.call("keyHold", { ...options });
  }

  async listWindows(): Promise<WindowInfo[]> {
    const raw = await this.call<{ windows: unknown }>("listWindows");
    return asArray<WindowInfo>(raw.windows);
  }

  async getActiveWindow(): Promise<WindowInfo | null> {
    return this.call<WindowInfo | null>("getActiveWindow");
  }

  async focusWindow(id: string): Promise<WindowInfo | null> {
    return this.call<WindowInfo | null>("focusWindow", { id });
  }

  async minimizeWindow(id: string): Promise<void> {
    await this.call("minimizeWindow", { id });
  }

  async maximizeWindow(id: string): Promise<void> {
    await this.call("maximizeWindow", { id });
  }

  async restoreWindow(id: string): Promise<void> {
    await this.call("restoreWindow", { id });
  }

  async resizeWindow(options: WindowResizeOptions): Promise<void> {
    await this.call("resizeWindow", { ...options });
  }

  async closeWindow(id: string): Promise<void> {
    await this.call("closeWindow", { id });
  }

  async launchApp(options: LaunchAppOptions): Promise<{ pid: number | null; target: string }> {
    return this.call<{ pid: number | null; target: string }>("launchApp", { ...options });
  }

  async getUiTree(options: UiTreeOptions = {}): Promise<UiTreeResult> {
    const raw = await this.call<UiTreeResult & { elements: unknown }>("getUiTree", { ...options });
    return {
      window: raw.window ?? null,
      elements: asArray(raw.elements),
      truncated: raw.truncated !== false || raw.elements == null,
    };
  }

  async background(request: BackgroundRequest): Promise<BackgroundResult> {
    return this.call<BackgroundResult>("background", { ...request });
  }

  async getClipboard(): Promise<string> {
    const raw = await this.call<{ text?: string }>("getClipboard");
    return raw.text ?? "";
  }

  async setClipboard(text: string): Promise<void> {
    await this.call("setClipboard", { text });
  }

  async dispose(): Promise<void> {
    this.disposed = true;
    this.failAllPending(new Error("WindowsDesktopDriver disposed."));
    this.cleanupChild();
  }
}
