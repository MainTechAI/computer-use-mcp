import type { DesktopDriver } from "../types.js";
import { LinuxDesktopDriver } from "./linux.js";
import { MacOsDesktopDriver } from "./macos.js";
import { WindowsDesktopDriver } from "./windows.js";

export function createDesktopDriver(platform: NodeJS.Platform = process.platform): DesktopDriver {
  switch (platform) {
    case "win32":
      return new WindowsDesktopDriver();
    case "darwin":
      return new MacOsDesktopDriver();
    case "linux":
      return new LinuxDesktopDriver();
    default:
      throw new Error(`Unsupported OS platform for native computer use: ${platform}`);
  }
}

export { WindowsDesktopDriver } from "./windows.js";
export { MacOsDesktopDriver } from "./macos.js";
export { LinuxDesktopDriver } from "./linux.js";
