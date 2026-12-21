import { conditionFields, recovery, validateCondition, waitForCondition } from "./observation.js";
import { randomUUID } from "node:crypto";
import type { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { z } from "zod";
import { assertInputAllowed, assertTargetWindowAllowed, type SafetyPolicyConfig } from "./policy.js";
import type { BackgroundControl, DesktopDriver, WindowInfo } from "./types.js";

export function registerBackgroundTool(server: McpServer, driver: DesktopDriver, policy: SafetyPolicyConfig) {
  const snapshots = new Map<string, { window: WindowInfo; expires: number; refs: Map<string, BackgroundControl> }>();
  let busy = false;
  server.tool(
    "computer_background",
    "Inspect a window from computer_windows, then invoke a button, toggle, select, or replace a field's entire value by ref. Targets native controls without moving the pointer or requesting focus. Apps may raise their own windows. Use verify.untilText to check a postcondition without repeating an action. Inspect pages replace refs for that window only. Never use for credentials.",
    {
      windowId: z.string().trim().min(1),
      action: z.enum(["inspect", "invoke", "toggle", "select", "setValue"]),
      ref: z.string().min(1).optional().describe("Ref from the latest inspection of this window, valid for 60s. Up to 16 windows retained."),
      text: z.string().max(16000).refine(s => !s.includes("\0")).optional().describe("Only for setValue. Empty string clears the field."),
      query: z.string().optional().describe('Only for action="inspect". Case-insensitive substring filter matching control name, role, or value.'),
      roles: z.array(z.string()).optional().describe('Only for action="inspect". Filter controls by role (case-insensitive, e.g. ["Button", "Edit", "CheckBox"]).'),
      offset: z.number().int().min(0).max(2500).optional().describe("For inspect, pass nextOffset with the same filters to read the next page."),
      verify: z.object({
        untilText: z.string().trim().min(1).max(200),
        ...conditionFields,
        timeoutMs: z.number().int().min(50).max(10000).optional(),
      }).strict().optional().describe("Actions only. Match a visible enabled accessible name by substring, optionally check state or wait for disappearance in the same window (default 3000ms). A failed check returns observed, the state it found."),
      maxControls: z.number().int().min(1).max(250).optional().describe('Only for action="inspect". Maximum matching controls to return (default: 250).'),
    },
    async ({ windowId, action, ref, text, query, roles, maxControls, offset, verify }) => {
      const error = (message: string) => ({ isError: true, structuredContent: { error: recovery(message) }, content: [{ type: "text" as const, text: message }] });
      const result = (value: unknown) => ({ content: [{ type: "text" as const, text: JSON.stringify(value) }] });
      if (busy) return error("Another background request is running. Wait for it to finish.");
      busy = true;
      try {
        if (action === "setValue" && text === undefined) return error("setValue requires text.");
        if (action !== "setValue" && text !== undefined) return error("Only setValue accepts text.");
        if (action !== "inspect" && (query !== undefined || roles !== undefined || maxControls !== undefined || offset !== undefined)) {
          return error("Only inspect accepts query, roles, maxControls, or offset.");
        }
        if (action === "inspect" && verify) return error("Only actions accept verify.");
        if (verify) validateCondition(verify);
        if (action === "inspect" && ref !== undefined) return error("Inspect without a ref.");
        const target = (await driver.listWindows()).find(w => w.id === windowId);
        if (!target || target.pid <= 0) return error("No visible window with this ID and a known process.");
        if (target.isMinimized) return error("Window minimized. Restore it first.");
        assertTargetWindowAllowed(policy, target);
        if (action === "inspect") {
          snapshots.delete(windowId);
          for (const [id, s] of snapshots) if (s.expires <= Date.now()) snapshots.delete(id);
          const { controls = [], truncated = false, totalControls, matchedControls } =
            await driver.background({ window: target, action, query, roles, offset, maxControls });
          const q = query?.trim().toLowerCase() || undefined;
          const wantedRoles = roles
            ?.map(r => r.trim().toLowerCase())
            .filter(Boolean);
          const roleSet = wantedRoles && wantedRoles.length > 0 ? new Set(wantedRoles) : undefined;
          const limit = maxControls ?? 250;
          const filtered = Boolean(q || roleSet);
          const matched = matchedControls !== undefined ? controls : controls.filter(control => {
            const roleOk = !roleSet || roleSet.has(control.role.toLowerCase());
            const queryOk = !q ||
              control.name.toLowerCase().includes(q) ||
              control.role.toLowerCase().includes(q) ||
              (control.value !== undefined && control.value.toLowerCase().includes(q));
            return roleOk && queryOk;
          });
          const start = offset ?? 0;
          const count = matchedControls ?? matched.length;
          const capped = count > start + limit;
          const skip = matchedControls !== undefined ? 0 : start;
          const refs = new Map<string, BackgroundControl>();
          const prefix = randomUUID().slice(0, 8);
          const items = matched.slice(skip, skip + limit).map((control, index) => {
            const id = prefix + "-" + (index + 1);
            refs.set(id, control);
            const { name, role, actions, value } = control;
            return { ref: id, name, role, actions, value };
          });
          if (snapshots.size >= 16) snapshots.delete(snapshots.keys().next().value!);
          snapshots.set(windowId, { window: { ...target }, expires: Date.now() + 60000, refs });
          const payload: Record<string, unknown> = {
            windowId,
            controls: items,
            truncated: truncated || capped,
          };
          if (filtered || capped || start) payload.totalControls = totalControls ?? controls.length;
          if (capped || start) payload.matchedControls = count;
          if (capped) payload.nextOffset = start + limit;
          if (truncated) payload.scanTruncated = true;
          return result(payload);
        }

        if (!ref) return error("Supply a control ref from a background inspection.");
        const snapshot = snapshots.get(windowId);
        const control = snapshot?.refs.get(ref);
        if (!snapshot || !control || Date.now() >= snapshot.expires ||
            snapshot.window.id !== windowId || snapshot.window.pid !== target.pid ||
            snapshot.window.processName !== target.processName || snapshot.window.title !== target.title) {
          return error("Unknown or stale background ref. Inspect the target window again.");
        }
        if (!control.actions.includes(action)) return error("This control does not support " + action + ".");
        const before = await driver.getActiveWindow();
        const cursor = await driver.getCursorPosition();
        assertInputAllowed(policy, cursor, target);
        if (policy.dryRun) return result({ windowId, action, ref, dryRun: true });
        await driver.background({ window: target, action, key: control.key, text });
        // Never try to restore focus or pointer position. A user may be working concurrently.
        const [after, point] = await Promise.allSettled([driver.getActiveWindow(), driver.getCursorPosition()]);
        const response: Record<string, unknown> = {
          windowId, action, ref, dispatched: true,
          focusChanged: before && after.status === "fulfilled" && after.value ? before.id !== after.value.id : null,
          cursorChanged: point.status === "fulfilled" ? cursor.x !== point.value.x || cursor.y !== point.value.y : null,
        };
        if (verify) {
          try {
            const check = await waitForCondition(driver, policy, verify, verify.timeoutMs ?? 3000, target);
            const { matched, waitedMs, observed, scanTruncated } = check;
            Object.assign(response, { verified: matched, timedOut: !matched, waitedMs, observed, scanTruncated });
          } catch (e) {
            Object.assign(response, { verified: false, timedOut: false, verificationError: recovery(String(e)) });
          }
        }
        return result(response);
      } catch (e) {
        return error(e instanceof Error ? e.message : String(e));
      } finally {
        busy = false;
      }
    },
  );
}
