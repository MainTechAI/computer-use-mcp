import { execFile } from "node:child_process";
import { fileURLToPath } from "node:url";
import type { BackgroundRequest, BackgroundResult } from "../types.js";

// Keep editable text out of command lines and environment variables.
export function backgroundHelper(platform: "macos" | "linux", request: BackgroundRequest): Promise<BackgroundResult> {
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
