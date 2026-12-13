import { describe, expect, it } from "vitest";

import {
  assertInputAllowed,
  assertTargetWindowAllowed,
  DEFAULT_POLICY,
  loadPolicyFromEnv,
} from "../src/policy.js";
import type { WindowInfo } from "../src/types.js";

const sampleWindow = (processName: string, title: string): WindowInfo => ({
  id: "100",
  pid: 1234,
  processName,
  title,
  bounds: { x: 0, y: 0, width: 800, height: 600 },
  isMinimized: false,
  isFocused: true,
});

describe("policy", () => {
  it("loads environment overrides safely", () => {
    const policy = loadPolicyFromEnv({
      COMPUTER_USE_FAILSAFE_CORNER: "true",
      COMPUTER_USE_ALLOWED_APPS: "Notepad, Chrome",
      COMPUTER_USE_BLOCKED_APPS: "1Password",
      COMPUTER_USE_MAX_BATCH_STEPS: "15",
      COMPUTER_USE_DRY_RUN: "1",
      COMPUTER_USE_MAX_WIDTH: "1024",
    });

    expect(policy.failsafeCorner).toBe(true);
    expect(policy.allowedApps).toEqual(["notepad", "chrome"]);
    expect(policy.blockedApps).toEqual(["1password"]);
    expect(policy.maxBatchSteps).toBe(15);
    expect(policy.dryRun).toBe(true);
    expect(policy.defaultMaxWidth).toBe(1024);
  });

  it("triggers failsafe corner when cursor is at top-left", () => {
    const policy = { ...DEFAULT_POLICY, failsafeCorner: true };
    expect(() => assertInputAllowed(policy, { x: 1, y: 0 }, sampleWindow("notepad", "Untitled"))).toThrow(
      /Emergency failsafe/,
    );
    expect(() =>
      assertInputAllowed(policy, { x: 200, y: 200 }, sampleWindow("notepad", "Untitled")),
    ).not.toThrow();
  });

  it("blocks password managers by default and enforces allowlist when configured", () => {
    expect(() =>
      assertInputAllowed(DEFAULT_POLICY, { x: 300, y: 300 }, sampleWindow("1Password", "Vault")),
    ).toThrow(/blocked app rule/);

    const strict = { ...DEFAULT_POLICY, allowedApps: ["notepad"] };
    expect(() =>
      assertTargetWindowAllowed(strict, sampleWindow("notepad", "Notes.txt")),
    ).not.toThrow();
    expect(() =>
      assertTargetWindowAllowed(strict, sampleWindow("powershell", "Terminal")),
    ).toThrow(/COMPUTER_USE_ALLOWED_APPS/);
  });
});
