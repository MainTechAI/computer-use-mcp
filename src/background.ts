import { randomUUID } from "node:crypto";
import type { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { z } from "zod";
import { assertInputAllowed, assertTargetWindowAllowed, type SafetyPolicyConfig } from "./policy.js";
import type { BackgroundControl, DesktopDriver, WindowInfo } from "./types.js";

export function registerBackgroundTool(server: McpServer, driver: DesktopDriver, policy: SafetyPolicyConfig) {
  // Keep native identifiers private and scoped to the most recent inspection.
  let snapshot: { window: WindowInfo; expires: number; refs: Map<string, BackgroundControl> } | undefined;
  let busy = false;
  server.tool(
    "computer_background",
    "Inspect a window from computer_windows, then invoke a button, toggle, select, or replace a field's entire value by ref. Targets native controls without moving the pointer or requesting focus. Apps may raise their own windows. Re-inspect to confirm effects. Never use for credentials.",
    {
      windowId: z.string().trim().min(1),
      action: z.enum(["inspect", "invoke", "toggle", "select", "setValue"]),
      ref: z.string().min(1).optional().describe("Control ref from the last background inspection, valid for 60 seconds."),
      text: z.string().max(16000).refine(s => !s.includes("\0")).optional().describe("Only for setValue. Empty string clears the field."),
      query: z.string().optional().describe('Only for action="inspect". Case-insensitive substring filter matching control name, role, or value.'),
      roles: z.array(z.string()).optional().describe('Only for action="inspect". Filter controls by role (case-insensitive, e.g. ["Button", "Edit", "CheckBox"]).'),
      maxControls: z.number().int().min(1).max(250).optional().describe('Only for action="inspect". Maximum matching controls to return (default: 250).'),
    },
    async ({ windowId, action, ref, text, query, roles, maxControls }) => {
      const error = (message: string) => ({ isError: true, content: [{ type: "text" as const, text: message }] });
      const result = (value: unknown) => ({ content: [{ type: "text" as const, text: JSON.stringify(value) }] });
      if (busy) return error("Another background request is running. Wait for it to finish.");
      busy = true;
      try {
        if (action === "setValue" && text === undefined) return error("setValue requires text.");
        if (action !== "setValue" && text !== undefined) return error("Only setValue accepts text.");
        if (action !== "inspect" && (query !== undefined || roles !== undefined || maxControls !== undefined)) {
          return error("Only inspect accepts query, roles, or maxControls.");
        }
        if (action === "inspect" && ref !== undefined) return error("Inspect without a ref.");
        const target = (await driver.listWindows()).find(w => w.id === windowId);
        if (!target || target.isMinimized || target.pid <= 0) return error("No visible, non-minimized window with this ID and a known process.");
        assertTargetWindowAllowed(policy, target);
        if (action === "inspect") {
          snapshot = undefined;
          const { controls = [], truncated = false } = await driver.background({ window: target, action });
          const q = query?.trim().toLowerCase() || undefined;
          const wantedRoles = roles
            ?.map(r => r.trim().toLowerCase())
            .filter(Boolean);
          const roleSet = wantedRoles && wantedRoles.length > 0 ? new Set(wantedRoles) : undefined;
          const limit = maxControls ?? 250;
          const filtered = Boolean(q || roleSet);
          const matched = controls.filter(control => {
            const roleOk = !roleSet || roleSet.has(control.role.toLowerCase());
            const queryOk = !q ||
              control.name.toLowerCase().includes(q) ||
              control.role.toLowerCase().includes(q) ||
              (control.value !== undefined && control.value.toLowerCase().includes(q));
            return roleOk && queryOk;
          });
          const capped = matched.length > limit;
          const refs = new Map<string, BackgroundControl>();
          const prefix = randomUUID().slice(0, 8);
          const items = matched.slice(0, limit).map((control, index) => {
            const id = prefix + "-" + (index + 1);
            refs.set(id, control);
            const { name, role, actions, value } = control;
            return { ref: id, name, role, actions, value };
          });
          snapshot = { window: { ...target }, expires: Date.now() + 60000, refs };
          const payload: Record<string, unknown> = {
            windowId,
            controls: items,
            truncated: truncated || capped,
          };
          if (filtered || capped) payload.totalControls = controls.length;
          if (capped) payload.matchedControls = matched.length;
          return result(payload);
        }

        if (!ref) return error("Supply a control ref from a background inspection.");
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
        return result({
          windowId, action, ref, dispatched: true,
          focusChanged: before && after.status === "fulfilled" && after.value ? before.id !== after.value.id : null,
          cursorChanged: point.status === "fulfilled" ? cursor.x !== point.value.x || cursor.y !== point.value.y : null,
        });
      } catch (e) {
        return error(e instanceof Error ? e.message : String(e));
      } finally {
        busy = false;
      }
    },
  );
}
