import { execFile } from "node:child_process";
import { fileURLToPath } from "node:url";
import type { BackgroundRequest, BackgroundResult, UiTreeOptions, UiTreeResult, WindowInfo } from "../types.js";

// Keep editable text out of command lines and environment variables.
type Platform = "macos" | "linux";
type TreeRequest = UiTreeOptions & { action: "tree"; window: WindowInfo };

export function backgroundHelper(platform: Platform, request: BackgroundRequest): Promise<BackgroundResult>;
export function backgroundHelper(platform: Platform, request: TreeRequest): Promise<UiTreeResult>;
export function backgroundHelper(platform: Platform, request: BackgroundRequest | TreeRequest): Promise<BackgroundResult | UiTreeResult> {
  const mac = platform === "macos";
  const script = fileURLToPath(new URL(mac ? "../../native/macos/background.swift" : "../../native/linux/background.py", import.meta.url));
  return new Promise((resolve, reject) => {
    const child = execFile(mac ? "swift" : "python3", [script], { timeout: 20000, maxBuffer: 2 ** 20 }, (err, stdout, stderr) => {
      if (err) {
        reject(new Error(stderr.trim().slice(0, 500) || err.message));
        return;
      }
      try {
        resolve(JSON.parse(stdout));
      } catch {
        reject(new Error("Invalid background helper response. Inspect before retrying."));
      }
    });
    child.stdin!.on("error", reject);
    child.stdin!.end(JSON.stringify(request));
  });
}
