import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { afterEach, describe, expect, it } from "vitest";

import {
  buildInstructionBlock,
  installAgentDocs,
  MARKER_END,
  MARKER_START,
  parseTargetsArg,
  removeManagedBlock,
  uninstallAgentDocs,
  upsertManagedBlock,
} from "../src/agentDocs.js";

const tmpDirs: string[] = [];

async function makeTmpDir(): Promise<string> {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), "t3-cua-docs-test-"));
  tmpDirs.push(dir);
  return dir;
}

afterEach(async () => {
  while (tmpDirs.length > 0) {
    const dir = tmpDirs.pop();
    if (dir) {
      await fs.rm(dir, { recursive: true, force: true });
    }
  }
});

describe("agentDocs", () => {
  it("updates the former registration name in place without duplicating managed instructions", () => {
    const old = "# My rules\n\n" + MARKER_START + "\n- **Server name:** `computer-use`\n" + MARKER_END + "\n";
    const updated = upsertManagedBlock(old, buildInstructionBlock());
    expect(updated).toContain("# My rules");
    expect(updated).toContain("- **Server name:** `desktop-control`");
    expect(updated).not.toContain("`computer-use`");
    expect(updated.split(MARKER_START)).toHaveLength(2);
  });

  it("upserts and removes managed blocks while preserving existing user instructions", () => {
    const existing = "# My Custom Rules\n\nAlways write tests.\n";
    const block = buildInstructionBlock();

    const installed = upsertManagedBlock(existing, block);
    expect(installed).toContain("# My Custom Rules");
    expect(installed).toContain("Always write tests.");
    expect(installed).toContain(MARKER_START);
    expect(installed).toContain(MARKER_END);

    // Idempotent re-upsert produces exact same content without duplication
    const second = upsertManagedBlock(installed, block);
    expect(second).toBe(installed);
    expect(second.split(MARKER_START).length - 1).toBe(1);

    // Clean removal restores user content intact
    const removed = removeManagedBlock(second);
    expect(removed.changed).toBe(true);
    expect(removed.next).toBe("# My Custom Rules\n\nAlways write tests.\n");
  });

  it("installs, updates idempotently, and cleanly uninstalls across Claude, Codex, Antigravity, and project targets", async () => {
    const fakeHome = await makeTmpDir();
    const fakeProject = await makeTmpDir();

    // Seed an existing CLAUDE.md to verify preservation
    const claudeMd = path.join(fakeHome, ".claude", "CLAUDE.md");
    await fs.mkdir(path.dirname(claudeMd), { recursive: true });
    await fs.writeFile(claudeMd, "# Existing Claude Rules\n", "utf8");

    const first = await installAgentDocs({
      homeDir: fakeHome,
      projectDir: fakeProject,
      targets: ["claude", "codex", "antigravity", "project"],
    });

    expect(first.operations.length).toBe(10);
    expect(first.operations.find((o) => o.path === claudeMd)?.action).toBe("updated");
    expect(
      first.operations.find((o) => o.path === path.join(fakeHome, ".codex", "AGENTS.md"))?.action,
    ).toBe("created");
    expect(
      first.operations.find((o) => o.path === path.join(fakeHome, ".gemini", "GEMINI.md"))?.action,
    ).toBe("created");
    expect(
      first.operations.find(
        (o) => o.path === path.join(fakeHome, ".gemini", "config", "skills", "computer-use", "SKILL.md"),
      )?.action,
    ).toBe("created");
    expect(
      first.operations.find((o) => o.path === path.join(fakeProject, "AGENTS.md"))?.action,
    ).toBe("created");

    const claudeContent = await fs.readFile(claudeMd, "utf8");
    expect(claudeContent).toContain("# Existing Claude Rules");
    expect(claudeContent).toContain("## Local Computer Use MCP (`desktop-control`)");
    const skill = await fs.readFile(path.join(fakeHome, ".claude", "skills", "computer-use", "SKILL.md"), "utf8");
    expect(skill).toContain("**`desktop-control`** MCP server");
    expect(claudeContent).toContain('Memory updates ("Remember that")');
    expect(claudeContent).toContain("ask the user where to save it");

    // Re-running is 100% idempotent
    const second = await installAgentDocs({
      homeDir: fakeHome,
      projectDir: fakeProject,
      targets: ["claude", "codex", "antigravity", "project"],
    });
    expect(second.operations.every((o) => o.action === "unchanged")).toBe(true);

    // Uninstalling preserves existing CLAUDE.md content and removes generated files
    const uninstalled = await uninstallAgentDocs({
      homeDir: fakeHome,
      projectDir: fakeProject,
      targets: ["claude", "codex", "antigravity", "project"],
    });
    expect(uninstalled.operations.find((o) => o.path === claudeMd)?.action).toBe("updated");
    expect(await fs.readFile(claudeMd, "utf8")).toBe("# Existing Claude Rules\n");
    await expect(fs.access(path.join(fakeHome, ".codex", "AGENTS.md"))).rejects.toThrow();
    await expect(
      fs.access(path.join(fakeHome, ".claude", "skills", "computer-use", "SKILL.md")),
    ).rejects.toThrow();
  });

  it("parses target lists and rejects invalid targets", () => {
    expect(parseTargetsArg(undefined)).toEqual(["claude", "codex", "antigravity"]);
    expect(parseTargetsArg("claude,codex")).toEqual(["claude", "codex"]);
    expect(parseTargetsArg("all")).toEqual(["claude", "codex", "antigravity", "project"]);
    expect(() => parseTargetsArg("claude,invalid")).toThrow(/Unknown target/);
  });

  it("syncs and uninstalls across all T3 Code projects while honoring exclusions", async () => {
    const fakeHome = await makeTmpDir();
    const projectsDir = path.join(fakeHome, ".t3", "projects");
    await fs.mkdir(path.join(projectsDir, "alpha"), { recursive: true });
    await fs.mkdir(path.join(projectsDir, "beta"), { recursive: true });
    await fs.mkdir(path.join(projectsDir, "skip-me"), { recursive: true });
    await fs.mkdir(path.join(projectsDir, ".hidden"), { recursive: true });

    const installed = await installAgentDocs({
      homeDir: fakeHome,
      targets: ["claude"],
      allT3Projects: true,
      excludeProjects: ["skip-me"],
    });

    const projectOps = installed.operations.filter((o) => o.target === "project");
    expect(projectOps.length).toBe(6); // alpha + beta x (AGENTS.md, CLAUDE.md, SKILL.md)
    expect(projectOps.some((o) => o.path.includes("skip-me"))).toBe(false);
    expect(projectOps.some((o) => o.path.includes(".hidden"))).toBe(false);

    const removed = await uninstallAgentDocs({
      homeDir: fakeHome,
      targets: ["claude"],
      allT3Projects: true,
      excludeProjects: ["skip-me"],
    });
    expect(removed.operations.filter((o) => o.target === "project").every((o) => o.action === "removed")).toBe(
      true,
    );
  });
});
