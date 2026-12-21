import { assertTargetWindowAllowed, type SafetyPolicyConfig } from "./policy.js";
import { z } from "zod";
import type { DesktopDriver, Point, UiElementNode, WindowInfo } from "./types.js";

export function recovery(message: string) {
  const cases: [RegExp, string, string][] = [
    [/failsafe|safety policy|allowed_apps/i, "policy_denied", "Stop and check the safety policy."],
    [/occluded/i, "window_occluded", "Inspect this window using computer_background."],
    [/captured window|focus changed/i, "stale_capture", "Take a fresh computer_screenshot."],
    [/minimized/i, "window_minimized", "Restore the window with permission before continuing."],
    [/no visible window|window changed|no focused window/i, "window_unavailable", "Use computer_windows list to choose a current window ID."],
    [/background ref|background inspection|stale/i, "stale_ref", "Run computer_background inspect on this window again."],
    [/^only |^invalid |requires |^supply |^inspect without/i, "invalid_arguments", "Check the tool schema and required fields."],
  ];
  const match = cases.find(([pattern]) => pattern.test(message));
  return match ? { code: match[1], hint: match[2] }
    : { code: "operation_failed", hint: "Inspect the current state before retrying any action." };
}

function sameWindow(a: WindowInfo, b: WindowInfo) {
  return a.id === b.id && a.pid === b.pid && a.processName === b.processName;
}

export function sameFrame(a: WindowInfo, b: WindowInfo) {
  return sameWindow(a, b) && !b.isMinimized &&
    a.bounds.x === b.bounds.x && a.bounds.y === b.bounds.y &&
    a.bounds.width === b.bounds.width && a.bounds.height === b.bounds.height;
}

export function checkObservation(window: WindowInfo | null, target: WindowInfo) {
  if (!window || window.id !== target.id || window.pid !== target.pid) {
    throw new Error("Window changed during accessibility inspection. List windows again.");
  }
}

export async function refreshTarget(driver: DesktopDriver, policy: SafetyPolicyConfig, target: WindowInfo) {
  const current = (await driver.listWindows()).find(w => sameWindow(w, target));
  if (!current) throw new Error("Window changed. List windows and capture again.");
  if (current.isMinimized) throw new Error("Window minimized. Restore it first.");
  assertTargetWindowAllowed(policy, current);
  return current;
}

export const conditionFields = {
  value: z.string().max(160).optional().describe("Exact field value on the untilText control, including empty. Never use for credentials."),
  toggleState: z.enum(["On", "Off", "Indeterminate"]).optional().describe("Expected toggle state on the untilText control."),
  absent: z.boolean().optional().describe("Wait for no visible accessible name containing untilText. Cannot combine with value or toggleState."),
};
type Condition = { untilText?: string } & z.infer<z.ZodObject<typeof conditionFields>>;

export function validateCondition(c: Condition) {
  const state = c.value !== undefined || c.toggleState !== undefined;
  if (!c.untilText && (state || c.absent !== undefined)) throw new Error("Supply untilText with value, toggleState or absent.");
  if (state && c.absent) throw new Error("Invalid condition. Use absent without value or toggleState.");
}

// Report the control an unmet condition was checked against, preferring one that
// is enabled and exposes the requested state. Passwords never reach this point.
function observed(matches: UiElementNode[], { value, toggleState }: Condition) {
  const relevant = (el: UiElementNode) => (value === undefined || typeof el.value === "string") &&
    (toggleState === undefined || el.toggleState !== undefined);
  const el = matches.find(m => m.isEnabled && relevant(m)) ?? matches.find(relevant) ?? matches[0];
  if (!el) return null;
  return {
    name: el.name, role: el.role, enabled: el.isEnabled,
    ...(typeof el.value === "string" && { value: el.value }),
    ...(el.valueTruncated && { valueTruncated: true }),
    ...(el.toggleState && { toggleState: el.toggleState }),
  };
}

export async function waitForCondition(driver: DesktopDriver, policy: SafetyPolicyConfig,
  condition: Condition, ms: number, pinned?: WindowInfo): Promise<{
    waitedMs: number; matched: boolean; windowId: string; role?: string; screen?: Point;
    observed?: ReturnType<typeof observed>; scanTruncated?: boolean;
  }> {
  const { untilText: query, value, toggleState, absent } = condition;
  if (!query) throw new Error("Supply untilText.");
  const start = performance.now();
  const target = pinned ?? await driver.getActiveWindow();
  if (!target) throw new Error("No focused window.");
  const needle = query.toLowerCase();
  while (true) {
    if (pinned) {
      await refreshTarget(driver, policy, pinned);
    } else {
      const active = await driver.getActiveWindow();
      if (!active || !sameWindow(active, target)) throw new Error("Focus changed. Take a new screenshot.");
      assertTargetWindowAllowed(policy, active);
    }
    const tree = await driver.getUiTree({ windowId: target.id, query, maxElements: 100, maxDepth: 15, requireComplete: absent });
    checkObservation(tree.window, target);
    const named = tree.elements.filter(el => !el.isPassword && !el.isOffscreen &&
      el.name.toLowerCase().includes(needle));
    const match = named.find(el => absent || (el.isEnabled &&
      (value === undefined || (!el.valueTruncated && el.value === value)) &&
      (toggleState === undefined || el.toggleState === toggleState)));
    const waitedMs = Math.round(performance.now() - start);
    if (absent) {
      if (!match && tree.truncated === false) {
        // A disappearing window can yield an empty tree during a long scan.
        await refreshTarget(driver, policy, target);
        return { waitedMs: Math.round(performance.now() - start), matched: true, windowId: target.id };
      }
    } else if (match) {
      return { waitedMs, matched: true, windowId: target.id, role: match.role, screen: match.center };
    }
    if (waitedMs >= ms) {
      return {
        waitedMs, matched: false, windowId: target.id, observed: observed(named, condition),
        ...(tree.truncated && { scanTruncated: true }),
      };
    }
    await new Promise(resolve => setTimeout(resolve, Math.min(ms - waitedMs, 200)));
  }
}

function difference(lines: string[], other: string[]) {
  const counts = new Map<string, number>();
  for (const line of other) counts.set(line, (counts.get(line) ?? 0) + 1);
  return lines.filter(line => {
    const n = counts.get(line) ?? 0;
    if (n) counts.set(line, n - 1);
    return !n;
  });
}

export class TreeHistory {
  private trees = new Map<string, string[]>();

  render(key: string, lines: string[], truncated: boolean, diff = false) {
    const previous = this.trees.get(key);
    this.trees.delete(key);
    if (!truncated) {
      this.trees.set(key, lines);
      if (this.trees.size > 8) this.trees.delete(this.trees.keys().next().value!);
    }
    if (!diff) return lines;
    if (!previous || truncated) return ["Full snapshot (no complete baseline or truncated result)", ...lines];
    const removed = difference(previous, lines);
    const added = difference(lines, previous);
    return [`Changes (+${added.length}, -${removed.length}):`,
      ...removed.map(l => "- " + l), ...added.map(l => "+ " + l)];
  }
}
