import type { Point, WindowInfo } from "./types.js";

export interface SafetyPolicyConfig {
  /** If true, moving the physical mouse to top-left corner (<= 2px, <= 2px) blocks further input actions as an emergency kill-switch. */
  failsafeCorner: boolean;
  /** Optional allowlist of process names or window titles (case-insensitive substring match). Empty = all apps allowed (except blockedApps). */
  allowedApps: string[];
  /** Optional blocklist of process names or window titles (case-insensitive substring match). Always enforced. */
  blockedApps: string[];
  /** Maximum steps allowed in a single computer_batch call. */
  maxBatchSteps: number;
  /** If true, input tools validate and report what would happen without injecting OS events. */
  dryRun: boolean;
  /** Default max width for screenshots to keep vision token usage optimal. */
  defaultMaxWidth: number;
}

export const DEFAULT_POLICY: SafetyPolicyConfig = {
  failsafeCorner: false,
  allowedApps: [],
  blockedApps: [
    "1password",
    "bitwarden",
    "keepass",
    "dashlane",
    "lastpass",
    "credentialuibroker",
  ],
  maxBatchSteps: 20,
  dryRun: false,
  defaultMaxWidth: 1280,
};

function parseCsvEnv(value: string | undefined): string[] | undefined {
  if (value === undefined) return undefined;
  return value
    .split(",")
    .map((item) => item.trim().toLowerCase())
    .filter(Boolean);
}

function parseBoolEnv(value: string | undefined, fallback: boolean): boolean {
  if (value === undefined) return fallback;
  const lower = value.trim().toLowerCase();
  if (lower === "1" || lower === "true" || lower === "yes" || lower === "on") return true;
  if (lower === "0" || lower === "false" || lower === "no" || lower === "off") return false;
  return fallback;
}

function parseIntEnv(value: string | undefined, fallback: number, min: number, max: number): number {
  if (value === undefined) return fallback;
  const parsed = Number.parseInt(value, 10);
  if (!Number.isFinite(parsed)) return fallback;
  return Math.max(min, Math.min(max, parsed));
}

export function loadPolicyFromEnv(env: NodeJS.ProcessEnv = process.env): SafetyPolicyConfig {
  const allowedApps = parseCsvEnv(env.COMPUTER_USE_ALLOWED_APPS) ?? DEFAULT_POLICY.allowedApps;
  const blockedApps = parseCsvEnv(env.COMPUTER_USE_BLOCKED_APPS) ?? DEFAULT_POLICY.blockedApps;

  return {
    failsafeCorner: parseBoolEnv(env.COMPUTER_USE_FAILSAFE_CORNER, DEFAULT_POLICY.failsafeCorner),
    allowedApps,
    blockedApps,
    maxBatchSteps: parseIntEnv(env.COMPUTER_USE_MAX_BATCH_STEPS, DEFAULT_POLICY.maxBatchSteps, 1, 50),
    dryRun: parseBoolEnv(env.COMPUTER_USE_DRY_RUN, DEFAULT_POLICY.dryRun),
    defaultMaxWidth: parseIntEnv(env.COMPUTER_USE_MAX_WIDTH, DEFAULT_POLICY.defaultMaxWidth, 320, 3840),
  };
}

function matchesAppPattern(window: WindowInfo, pattern: string): boolean {
  const needle = pattern.toLowerCase();
  return (
    window.processName.toLowerCase().includes(needle) ||
    window.title.toLowerCase().includes(needle)
  );
}

/**
 * Enforces emergency failsafe corner & app allow/block policies before injecting OS input.
 */
export function assertInputAllowed(
  policy: SafetyPolicyConfig,
  cursor: Point,
  activeWindow: WindowInfo | null,
): void {
  if (policy.failsafeCorner && cursor.x <= 2 && cursor.y <= 2) {
    throw new Error(
      "Emergency failsafe triggered: cursor is in the top-left corner (<=2, <=2). Move the mouse away from the corner to resume computer use.",
    );
  }

  if (!activeWindow) {
    return;
  }

  for (const blocked of policy.blockedApps) {
    if (matchesAppPattern(activeWindow, blocked)) {
      throw new Error(
        `Action blocked by safety policy: active window "${activeWindow.title}" (${activeWindow.processName}) matches blocked app rule "${blocked}". Ask the user to handle authentication or sensitive apps directly.`,
      );
    }
  }

  if (policy.allowedApps.length > 0) {
    const allowed = policy.allowedApps.some((pattern) => matchesAppPattern(activeWindow, pattern));
    if (!allowed) {
      throw new Error(
        `Action blocked by safety policy: active window "${activeWindow.title}" (${activeWindow.processName}) is not in COMPUTER_USE_ALLOWED_APPS (${policy.allowedApps.join(", ")}).`,
      );
    }
  }
}

export function assertTargetWindowAllowed(policy: SafetyPolicyConfig, targetWindow: WindowInfo): void {
  for (const blocked of policy.blockedApps) {
    if (matchesAppPattern(targetWindow, blocked)) {
      throw new Error(
        `Window "${targetWindow.title}" (${targetWindow.processName}) is blocked by safety policy rule "${blocked}".`,
      );
    }
  }

  if (policy.allowedApps.length > 0) {
    const allowed = policy.allowedApps.some((pattern) => matchesAppPattern(targetWindow, pattern));
    if (!allowed) {
      throw new Error(
        `Window "${targetWindow.title}" (${targetWindow.processName}) is not in COMPUTER_USE_ALLOWED_APPS (${policy.allowedApps.join(", ")}).`,
      );
    }
  }
}
