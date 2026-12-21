import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { T3_SERVER_NAME } from "./registration.js";

export type AgentDocTarget = "claude" | "codex" | "antigravity" | "project";

export const ALL_GLOBAL_TARGETS: AgentDocTarget[] = ["claude", "codex", "antigravity"];
export const ALL_TARGETS: AgentDocTarget[] = ["claude", "codex", "antigravity", "project"];

export const MARKER_START = "<!-- computer-use-mcp:start -->";
export const MARKER_END = "<!-- computer-use-mcp:end -->";

export interface InstallAgentDocsOptions {
  homeDir?: string;
  projectDir?: string;
  targets?: AgentDocTarget[];
  /** When true, also installs/uninstalls in every project directory under t3ProjectsDir (~/.t3/projects). */
  allT3Projects?: boolean;
  /** Directory containing T3 Code project folders. Defaults to ~/.t3/projects. */
  t3ProjectsDir?: string;
  /** Optional list of project directory names to skip when allT3Projects is enabled. */
  excludeProjects?: string[];
  dryRun?: boolean;
}

export interface FileOperationResult {
  target: AgentDocTarget;
  kind: "instructions" | "skill";
  path: string;
  action: "created" | "updated" | "unchanged" | "removed" | "skipped";
}

export interface AgentDocsReport {
  mode: "install" | "uninstall";
  dryRun: boolean;
  targets: AgentDocTarget[];
  operations: FileOperationResult[];
}

export function buildInstructionBlock(): string {
  const server = `\`${T3_SERVER_NAME}\``;
  return [
    MARKER_START,
    `## Local Computer Use MCP (${server})`,
    "",
    `This environment includes the local **${server}** MCP server for native desktop control across T3 Code agents (Windows, macOS, and Linux).`,
    "",
    `- **Server name:** ${server}`,
    "- **Tools:** `computer_status`, `computer_screenshot`, `computer_zoom`, `computer_mouse`, `computer_keyboard`, `computer_batch`, `computer_windows`, `computer_ui_tree`, `computer_background`, `computer_clipboard`, `computer_wait`",
    "- **Background control:** Use `computer_windows` to choose the exact window ID, then `computer_background` to inspect, act by ref and check the result. Narrow `inspect` with `query`, `roles` and `maxControls`. Add `verify: {untilText, value | toggleState | absent, timeoutMs}` to an action to confirm its effect in the same call. On failure read `observed` before repeating anything. `computer_wait` takes the same conditions, and `computer_ui_tree` accepts `diff: true`. These options work even if a cached tool schema omits them. Do not switch to foreground input without permission.",
    `- **When to use:** Use ${server} whenever a task requires inspecting or operating native desktop apps, windows, mouse clicks/drags/scrolls, keyboard shortcuts, or OS UI automation outside the T3 preview browser.`,
    "- **Browser / mobile priority:** For web pages inside T3 Code, still prefer `preview_*` tools first; for iOS/Android simulators, prefer `device_*` tools first.",
    "- **Workflow:**",
    "  1. Call `computer_screenshot` (or `computer_status`) first to capture the desktop and establish the image coordinate space.",
    "  2. Pass `(x, y)` coordinates directly from the latest screenshot (`coordSpace: \"image\"`, default) to `computer_mouse` or `computer_batch`; coordinates are automatically DPI-scaled to physical screen pixels.",
    "  3. Use `computer_zoom` for tiny text/icons and `computer_ui_tree` to inspect structured native UI controls.",
    "  4. Use `computer_batch` to run multi-step sequences (focus → click → shortcut → type → Enter → screenshot) in a single round-trip.",
    "- **Safety:** Never type passwords or operate password managers (`1password`, `bitwarden`, `keepass`, etc. are blocked by default). Ask the user for authentication or destructive confirmations. Moving the mouse to top-left `(0, 0)` triggers the emergency failsafe when enabled.",
    "- **Memory updates (\"Remember that\"):** If the user asks to remember a preference, workflow, or rule and the target scope is ambiguous or you are unsure where to store it, ask the user where to save it before writing: (1) all vendors globally (`~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`, `~/.gemini/GEMINI.md` + `~/.gemini/config/GEMINI.md`), (2) one specific vendor, (3) the current project only (`AGENTS.md` / `CLAUDE.md`), or (4) all T3 Code projects (`~/.t3/projects/*` via `--all-t3-projects`).",
    MARKER_END,
  ].join("\n");
}

export function buildSkillMarkdown(): string {
  return `---
name: computer-use
description: >-
  Native desktop mouse, keyboard, screenshot, zoom, window, clipboard, and UI Automation control
  through the local ${T3_SERVER_NAME} MCP server configured in T3 Code. Use when a task requires
  seeing or operating native desktop applications on Windows, macOS, or Linux.
---

# Computer Use (\`${T3_SERVER_NAME}\` MCP Server)

Use the local **\`${T3_SERVER_NAME}\`** MCP server to inspect and control native desktop apps on this machine.

> Prefer T3 Code's \`preview_*\` tools for web pages inside T3 and \`device_*\` tools for mobile simulators/emulators unless the user asks to control a native desktop browser or desktop app directly.

## Available Tools

| Tool | Purpose |
| --- | --- |
| \`computer_status\` | Inspect displays, DPI scale factors, virtual desktop bounds, cursor position, active window, permissions, and safety policy |
| \`computer_screenshot\` | Capture primary display, specific display, all displays, or a window with cursor crosshair and image-to-screen mapping |
| \`computer_zoom\` | Crop \`[x1, y1, x2, y2]\` at 1:1 native PNG resolution and re-anchor coordinates to the zoomed region |
| \`computer_mouse\` | \`move\`, \`click\`/\`left_click\`, \`right_click\`, \`middle_click\`, \`double_click\`, \`triple_click\`, \`down\`, \`up\`, \`drag\`, \`scroll\` |
| \`computer_keyboard\` | Unicode \`type\`, key/chord \`press\` (e.g. \`ctrl+shift+p\`, \`alt+tab\`, \`win+r\`), \`down\`, \`up\`, \`hold\` |
| \`computer_batch\` | Run up to 20 sequential actions (\`focus_window\`, \`move\`, \`click\`, \`drag\`, \`scroll\`, \`type\`, \`press\`, \`wait\`) + closing screenshot |
| \`computer_windows\` | \`list\`, \`active\`, \`focus\`, \`minimize\`, \`maximize\`, \`restore\`, \`resize\`, \`close\`, \`launch\` |
| \`computer_ui_tree\` | Inspect native UI Automation / accessibility controls with \`@screen\` and \`@img\` click centers (password fields redacted) |
| \`computer_background\` | Inspect a specific window and use a returned ref to invoke, toggle, select or replace a value without global input |
| \`computer_clipboard\` | \`get\` / \`set\` system clipboard plain text |
| \`computer_wait\` | Wait 50–10000ms or for untilText in windowId, the last captured window or the foreground |

## Recommended Loop

1. Call \`computer_screenshot\` (or \`computer_status\`) to observe the screen and set the active image coordinate space.
   For background tasks, list windows and use \`computer_background\` with an exact window ID and \`inspect\`. Use only listed actions. Ask before switching to foreground input. Refs expire after 60 seconds or another inspection of that window. Page with nextOffset as offset. Use verify.untilText to match a control by name. Add value for exact text, toggleState for On, Off or Indeterminate, or absent: true for disappearance. The same conditions work on computer_wait. A failed check returns observed, the current state of the closest matching control, or null if none has that name. Never repeat a dispatched action on timeout without checking its effects.
2. Target UI elements using coordinates directly from the screenshot (\`coordSpace: "image"\` is default) or inspect exact control centers with \`computer_ui_tree\`.
   Use diff=true for repeated tree reads. If a window image is stale or covered, refresh the screenshot or inspect background controls. Check structuredContent.error for a recovery hint.
3. For tiny labels or dense controls, call \`computer_zoom\` first, then click inside the zoomed PNG.
4. Combine multi-step sequences (e.g. \`focus_window\` → \`click\` → \`ctrl+a\` → \`type\` → \`Enter\`) into \`computer_batch\` for speed.
5. Verify the outcome using the returned closing screenshot before continuing.

## Safety Rules

- Never enter credentials, 2FA codes, or interact with password managers — ask the user to complete authentication.
- Confirm with the user before destructive actions, purchases, sending messages, or changing OS security settings.
- If \`COMPUTER_USE_FAILSAFE_CORNER=true\`, moving the physical mouse to top-left \`(0, 0)\` immediately halts input.

## Cross-Vendor Memory Updates

- When the user says *"Remember that..."* or asks to persist a rule/preference and the destination isn't explicit (or you are unsure where to write it), ask the user to choose:
  1. **All vendors globally** (\`~/.claude/CLAUDE.md\`, \`~/.codex/AGENTS.md\`, \`~/.gemini/GEMINI.md\` & \`~/.gemini/config/GEMINI.md\`)
  2. **A specific vendor only** (Claude, Codex, or Antigravity)
  3. **This project only** (\`AGENTS.md\` / \`CLAUDE.md\` in the repository root)
  4. **All T3 Code projects** (\`~/.t3/projects/*\`, which can be synced with \`--all-t3-projects\`)
`;
}

/**
 * Inserts or replaces the managed computer-use block in a Markdown file while preserving all
 * surrounding user-authored content verbatim.
 */
export function upsertManagedBlock(existing: string | null, block: string): string {
  const normalizedBlock = block.trimEnd();
  if (existing === null || existing.trim().length === 0) {
    return `${normalizedBlock}\n`;
  }

  const startIdx = existing.indexOf(MARKER_START);
  const endIdx = existing.indexOf(MARKER_END);

  if (startIdx !== -1 && endIdx !== -1 && endIdx > startIdx) {
    const before = existing.slice(0, startIdx);
    const after = existing.slice(endIdx + MARKER_END.length);
    const merged = `${before}${normalizedBlock}${after}`;
    return merged.endsWith("\n") ? merged : `${merged}\n`;
  }

  const trimmedRight = existing.replace(/\s+$/, "");
  return `${trimmedRight}\n\n${normalizedBlock}\n`;
}

/**
 * Removes only the managed computer-use block from a Markdown file.
 * Returns null if the file becomes completely empty after removal.
 */
export function removeManagedBlock(existing: string): { next: string | null; changed: boolean } {
  const startIdx = existing.indexOf(MARKER_START);
  const endIdx = existing.indexOf(MARKER_END);

  if (startIdx === -1 || endIdx === -1 || endIdx <= startIdx) {
    return { next: existing, changed: false };
  }

  const before = existing.slice(0, startIdx).replace(/[ \t]*\r?\n?$/, "");
  const after = existing.slice(endIdx + MARKER_END.length).replace(/^\r?\n?[ \t]*/, "");

  if (!before.trim() && !after.trim()) {
    return { next: null, changed: true };
  }
  if (!before.trim()) {
    return { next: after.endsWith("\n") ? after : `${after}\n`, changed: true };
  }
  if (!after.trim()) {
    return { next: before.endsWith("\n") ? before : `${before}\n`, changed: true };
  }

  const combined = `${before}\n\n${after}`;
  return { next: combined.endsWith("\n") ? combined : `${combined}\n`, changed: true };
}

interface TargetPlanItem {
  target: AgentDocTarget;
  kind: "instructions" | "skill";
  filePath: string;
}

async function discoverT3ProjectDirs(
  t3ProjectsDir: string,
  excludeProjects: string[] = [],
): Promise<string[]> {
  const excluded = new Set(excludeProjects.map((name) => name.trim().toLowerCase()).filter(Boolean));
  let entries;
  try {
    entries = await fs.readdir(t3ProjectsDir, { withFileTypes: true });
  } catch (err) {
    if ((err as NodeJS.ErrnoException).code === "ENOENT") {
      return [];
    }
    throw err;
  }

  return entries
    .filter((entry) => entry.isDirectory() && !entry.name.startsWith("."))
    .filter((entry) => !excluded.has(entry.name.toLowerCase()))
    .map((entry) => path.join(t3ProjectsDir, entry.name))
    .sort((a, b) => a.localeCompare(b));
}

function resolvePlan(
  targets: AgentDocTarget[],
  homeDir: string,
  projectDir?: string,
  extraProjectDirs: string[] = [],
): TargetPlanItem[] {
  const items: TargetPlanItem[] = [];
  const seen = new Set<string>();
  const add = (target: AgentDocTarget, kind: "instructions" | "skill", filePath: string) => {
    const resolved = path.resolve(filePath);
    if (seen.has(resolved)) return;
    seen.add(resolved);
    items.push({ target, kind, filePath: resolved });
  };

  const addProjectRoot = (root: string) => {
    add("project", "instructions", path.join(root, "AGENTS.md"));
    add("project", "instructions", path.join(root, "CLAUDE.md"));
    add("project", "skill", path.join(root, ".agents", "skills", "computer-use", "SKILL.md"));
  };

  for (const target of targets) {
    switch (target) {
      case "claude":
        add("claude", "instructions", path.join(homeDir, ".claude", "CLAUDE.md"));
        add("claude", "skill", path.join(homeDir, ".claude", "skills", "computer-use", "SKILL.md"));
        break;
      case "codex":
        add("codex", "instructions", path.join(homeDir, ".codex", "AGENTS.md"));
        add("codex", "skill", path.join(homeDir, ".codex", "skills", "computer-use", "SKILL.md"));
        break;
      case "antigravity":
        add("antigravity", "instructions", path.join(homeDir, ".gemini", "GEMINI.md"));
        add("antigravity", "instructions", path.join(homeDir, ".gemini", "config", "GEMINI.md"));
        add(
          "antigravity",
          "skill",
          path.join(homeDir, ".gemini", "config", "skills", "computer-use", "SKILL.md"),
        );
        break;
      case "project": {
        const root = projectDir ? path.resolve(projectDir) : process.cwd();
        addProjectRoot(root);
        break;
      }
    }
  }

  for (const dir of extraProjectDirs) {
    addProjectRoot(path.resolve(dir));
  }

  return items;
}

async function readFileIfExists(filePath: string): Promise<string | null> {
  try {
    return await fs.readFile(filePath, "utf8");
  } catch (err) {
    if ((err as NodeJS.ErrnoException).code === "ENOENT") {
      return null;
    }
    throw err;
  }
}

export function parseTargetsArg(raw?: string): AgentDocTarget[] {
  if (!raw || !raw.trim()) {
    return [...ALL_GLOBAL_TARGETS];
  }
  const tokens = raw
    .split(",")
    .map((s) => s.trim().toLowerCase())
    .filter(Boolean);

  if (tokens.includes("all")) {
    return [...ALL_TARGETS];
  }

  const out: AgentDocTarget[] = [];
  for (const token of tokens) {
    if (
      token === "claude" ||
      token === "codex" ||
      token === "antigravity" ||
      token === "project"
    ) {
      if (!out.includes(token)) out.push(token);
    } else {
      throw new Error(
        `Unknown target "${token}". Supported targets: claude, codex, antigravity, project, all.`,
      );
    }
  }
  return out.length > 0 ? out : [...ALL_GLOBAL_TARGETS];
}

export async function installAgentDocs(
  options: InstallAgentDocsOptions = {},
): Promise<AgentDocsReport> {
  const homeDir = options.homeDir ?? os.homedir();
  const targets = options.targets && options.targets.length > 0 ? options.targets : [...ALL_GLOBAL_TARGETS];
  const dryRun = Boolean(options.dryRun);
  const extraProjectDirs = options.allT3Projects
    ? await discoverT3ProjectDirs(
        options.t3ProjectsDir ?? path.join(homeDir, ".t3", "projects"),
        options.excludeProjects,
      )
    : [];
  const plan = resolvePlan(targets, homeDir, options.projectDir, extraProjectDirs);

  const instructionBlock = buildInstructionBlock();
  const skillContent = buildSkillMarkdown();
  const operations: FileOperationResult[] = [];

  for (const item of plan) {
    const existing = await readFileIfExists(item.filePath);
    const nextContent =
      item.kind === "instructions"
        ? upsertManagedBlock(existing, instructionBlock)
        : skillContent;

    if (existing === nextContent) {
      operations.push({
        target: item.target,
        kind: item.kind,
        path: item.filePath,
        action: "unchanged",
      });
      continue;
    }

    const action = existing === null ? "created" : "updated";
    if (!dryRun) {
      await fs.mkdir(path.dirname(item.filePath), { recursive: true });
      await fs.writeFile(item.filePath, nextContent, "utf8");
    }
    operations.push({
      target: item.target,
      kind: item.kind,
      path: item.filePath,
      action,
    });
  }

  return {
    mode: "install",
    dryRun,
    targets,
    operations,
  };
}

export async function uninstallAgentDocs(
  options: InstallAgentDocsOptions = {},
): Promise<AgentDocsReport> {
  const homeDir = options.homeDir ?? os.homedir();
  const targets = options.targets && options.targets.length > 0 ? options.targets : [...ALL_GLOBAL_TARGETS];
  const dryRun = Boolean(options.dryRun);
  const extraProjectDirs = options.allT3Projects
    ? await discoverT3ProjectDirs(
        options.t3ProjectsDir ?? path.join(homeDir, ".t3", "projects"),
        options.excludeProjects,
      )
    : [];
  const plan = resolvePlan(targets, homeDir, options.projectDir, extraProjectDirs);

  const operations: FileOperationResult[] = [];

  for (const item of plan) {
    const existing = await readFileIfExists(item.filePath);
    if (existing === null) {
      operations.push({
        target: item.target,
        kind: item.kind,
        path: item.filePath,
        action: "skipped",
      });
      continue;
    }

    if (item.kind === "skill") {
      if (!dryRun) {
        await fs.rm(item.filePath, { force: true });
        // Try removing empty computer-use skill directory cleanly
        try {
          await fs.rmdir(path.dirname(item.filePath));
        } catch {
          // Directory not empty or already gone; ignore
        }
      }
      operations.push({
        target: item.target,
        kind: item.kind,
        path: item.filePath,
        action: "removed",
      });
      continue;
    }

    const { next, changed } = removeManagedBlock(existing);
    if (!changed) {
      operations.push({
        target: item.target,
        kind: item.kind,
        path: item.filePath,
        action: "unchanged",
      });
      continue;
    }

    if (!dryRun) {
      if (next === null) {
        await fs.rm(item.filePath, { force: true });
      } else {
        await fs.writeFile(item.filePath, next, "utf8");
      }
    }
    operations.push({
      target: item.target,
      kind: item.kind,
      path: item.filePath,
      action: next === null ? "removed" : "updated",
    });
  }

  return {
    mode: "uninstall",
    dryRun,
    targets,
    operations,
  };
}
