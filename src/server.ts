import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import type { CallToolResult } from "@modelcontextprotocol/sdk/types.js";
import { z } from "zod";

import {
  resolveToScreenPoint,
  resolveZoomRegion,
  screenPointToImage,
} from "./coordinates.js";
import { parseKeyChord } from "./keys.js";
import { checkObservation, recovery, refreshTarget, sameFrame, TreeHistory, conditionFields, validateCondition, waitForCondition } from "./observation.js";
import { registerBackgroundTool } from "./background.js";
import {
  assertInputAllowed,
  assertTargetWindowAllowed,
  loadPolicyFromEnv,
  type SafetyPolicyConfig,
} from "./policy.js";
import type {
  CaptureMapping,
  CoordSpace,
  DesktopDriver,
  ModifierKey,
  MouseButton,
  Point,
  Rect,
  ScreenshotResult,
  WindowInfo,
} from "./types.js";

export const SERVER_NAME = "computer-use-mcp-t3-code";
export const SERVER_VERSION = "0.1.0";

const ModifierSchema = z.enum(["ctrl", "shift", "alt", "meta"]);
const ButtonSchema = z.enum(["left", "right", "middle"]);
const CoordSpaceSchema = z.enum(["image", "screen"]);

export interface ComputerUseServerOptions {
  driver: DesktopDriver;
  policy?: SafetyPolicyConfig;
}

interface SessionState {
  lastCapture: CaptureMapping | null;
  captureWindow?: WindowInfo;
  lastVirtualBounds: Rect | null;
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function formatError(err: unknown): CallToolResult {
  const message = err instanceof Error ? err.message : String(err);
  return {
    isError: true,
    structuredContent: { error: recovery(message) },
    content: [{ type: "text", text: `Error: ${message}` }],
  };
}

function formatScreenshotPayload(
  shot: ScreenshotResult,
  extra?: Record<string, unknown>,
  windows?: WindowInfo[],
): CallToolResult {
  const { mapping, cursor, activeWindow } = shot;
  const cursorInImage =
    cursor.x >= mapping.originX &&
    cursor.x < mapping.originX + mapping.sourceWidth &&
    cursor.y >= mapping.originY &&
    cursor.y < mapping.originY + mapping.sourceHeight
      ? screenPointToImage(cursor, mapping)
      : null;

  const meta: Record<string, unknown> = {
    capture: {
      label: mapping.label,
      imageWidth: mapping.imageWidth,
      imageHeight: mapping.imageHeight,
      originX: mapping.originX,
      originY: mapping.originY,
      sourceWidth: mapping.sourceWidth,
      sourceHeight: mapping.sourceHeight,
      scaleX: Number(mapping.scaleX.toFixed(4)),
      scaleY: Number(mapping.scaleY.toFixed(4)),
      mimeType: shot.mimeType,
    },
    cursor: {
      screen: cursor,
      image: cursorInImage,
    },
    activeWindow: activeWindow
      ? {
          id: activeWindow.id,
          processName: activeWindow.processName,
          title: activeWindow.title,
          bounds: activeWindow.bounds,
        }
      : null,
    coordinateHint:
      'Pass x,y in this screenshot\'s image coordinates (0..imageWidth, 0..imageHeight) with default coordSpace="image", or raw physical pixels with coordSpace="screen".',
    ...extra,
  };

  if (windows) {
    meta.windows = windows.map((w) => ({
      id: w.id,
      processName: w.processName,
      title: w.title,
      bounds: w.bounds,
      isMinimized: w.isMinimized,
      isFocused: w.isFocused,
    }));
  }

  // Always emit text before image for optimal vision-model coordinate localization.
  return {
    content: [
      { type: "text", text: JSON.stringify(meta, null, 2) },
      { type: "image", data: shot.base64, mimeType: shot.mimeType },
    ],
  };
}

async function resolveVirtualBounds(
  driver: DesktopDriver,
  state: SessionState,
): Promise<Rect> {
  if (state.lastVirtualBounds) {
    return state.lastVirtualBounds;
  }
  const status = await driver.getStatus();
  state.lastVirtualBounds = status.virtualBounds;
  return status.virtualBounds;
}

function matchesProcessName(processName: string, needle: string): boolean {
  const hay = processName.toLowerCase();
  const q = needle.toLowerCase();
  if (hay.includes(q)) return true;
  if (q.endsWith(".exe") && q.length > 4) {
    return hay.includes(q.slice(0, -4));
  }
  return false;
}

function matchesWindowFilters(
  w: WindowInfo,
  query: { windowId?: string; title?: string; processName?: string },
): boolean {
  const idNeedle = query.windowId?.trim();
  const titleNeedle = query.title?.trim().toLowerCase();
  const procNeedle = query.processName?.trim();
  const idOk = !idNeedle || w.id === idNeedle;
  const titleOk = !titleNeedle || w.title.toLowerCase().includes(titleNeedle);
  const procOk = !procNeedle || matchesProcessName(w.processName, procNeedle);
  return idOk && titleOk && procOk;
}

async function findMatchingWindow(
  driver: DesktopDriver,
  query: { windowId?: string; title?: string; processName?: string },
): Promise<WindowInfo> {
  const windows = await driver.listWindows();
  if (query.windowId) {
    const exact = windows.find((w) => matchesWindowFilters(w, query));
    if (!exact) {
      throw new Error(`No visible window found with windowId="${query.windowId}".`);
    }
    return exact;
  }

  const match = windows.find((w) => matchesWindowFilters(w, query));

  if (!match) {
    throw new Error(
      `No visible window matched (title=${JSON.stringify(query.title)}, processName=${JSON.stringify(query.processName)}). Call computer_windows with action="list" to see open windows.`,
    );
  }
  return match;
}

async function checkSafetyBeforeInput(
  driver: DesktopDriver,
  policy: SafetyPolicyConfig,
): Promise<{ cursor: Point; activeWindow: WindowInfo | null }> {
  const [cursor, activeWindow] = await Promise.all([
    driver.getCursorPosition(),
    driver.getActiveWindow(),
  ]);
  assertInputAllowed(policy, cursor, activeWindow);
  return { cursor, activeWindow };
}

function computeScrollDeltas(opts: {
  deltaX?: number;
  deltaY?: number;
  direction?: "up" | "down" | "left" | "right";
  amount?: number;
}): { deltaX: number; deltaY: number } {
  if (opts.deltaX !== undefined || opts.deltaY !== undefined) {
    return {
      deltaX: Math.round(opts.deltaX ?? 0),
      deltaY: Math.round(opts.deltaY ?? 0),
    };
  }
  const notches = opts.amount ?? 3;
  const px = Math.round(notches * 120);
  switch (opts.direction) {
    case "up":
      return { deltaX: 0, deltaY: -px };
    case "down":
      return { deltaX: 0, deltaY: px };
    case "left":
      return { deltaX: -px, deltaY: 0 };
    case "right":
      return { deltaX: px, deltaY: 0 };
    default:
      return { deltaX: 0, deltaY: px };
  }
}

export function createComputerUseServer(options: ComputerUseServerOptions): McpServer {
  const { driver } = options;
  const policy = options.policy ?? loadPolicyFromEnv();
  const state: SessionState = {
    lastCapture: null,
    lastVirtualBounds: null,
  };

  const history = new TreeHistory();

  async function guardImageInput(args: {
    action: string; coordSpace?: CoordSpace; x?: number; y?: number;
    fromX?: number; fromY?: number; toX?: number; toY?: number;
  }, bounds: Rect) {
    const captured = state.captureWindow;
    const mapping = state.lastCapture;
    if (!captured || args.coordSpace === "screen" ||
        (args.action === "up" && args.x === undefined && args.y === undefined)) return;
    const point = (x?: number, y?: number) => {
      if (x === undefined || y === undefined) throw new Error("Missing image coordinate.");
      return resolveToScreenPoint(x, y, "image", mapping, bounds).screen;
    };
    const points = args.action === "drag"
      ? [point(args.fromX, args.fromY), point(args.toX, args.toY)]
      : [args.x === undefined && args.y === undefined ? await driver.getCursorPosition() : point(args.x, args.y)];
    const current = await refreshTarget(driver, policy, captured);
    if (!sameFrame(captured, current)) throw new Error("Captured window moved or resized. Take a new screenshot.");
    for (const pt of points) {
      const hit = await driver.windowAtPoint?.(pt);
      if (hit?.id !== captured.id) throw new Error("Captured window is occluded or unavailable at this point. Use computer_background or take a new screenshot.");
    }
    if (mapping !== state.lastCapture) throw new Error("Captured window changed during input checks. Take a new screenshot.");
  }

  const server = new McpServer(
    {
      name: SERVER_NAME,
      version: SERVER_VERSION,
    },
    {
      instructions: [
        "Native desktop computer use for T3 Code (full DPI-aware mouse, keyboard, screenshot, zoom, window, clipboard, and accessibility control).",
        "Workflow: 1) Call computer_screenshot (or computer_status) first to see the desktop and establish the image coordinate space. 2) Use computer_mouse, computer_keyboard, or computer_batch with coordinates directly from that screenshot. 3) Use computer_zoom to inspect small text/icons at full native resolution. 4) Use computer_ui_tree to inspect structured native UI controls and exact centers.",
        "Use computer_background with an explicit window ID for accessible controls without moving the real pointer. Never fall back to foreground input without permission.",
        "Safety: Never type passwords or operate password managers; ask the user to handle logins and sensitive confirmations.",
      ].join(" "),
    },
  );

  // 1. computer_status
  server.tool(
    "computer_status",
    "Inspect desktop displays, DPI scale factors, virtual desktop bounds, current mouse cursor position, active window, OS permissions, and active safety policy.",
    {},
    async () => {
      try {
        const status = await driver.getStatus();
        state.lastVirtualBounds = status.virtualBounds;
        return {
          content: [
            {
              type: "text",
              text: JSON.stringify(
                {
                  ...status,
                  policy,
                  lastCapture: state.lastCapture,
                },
                null,
                2,
              ),
            },
          ],
        };
      } catch (err) {
        return formatError(err);
      }
    },
  );

  // 2. computer_screenshot
  server.tool(
    "computer_screenshot",
    "Capture a screenshot of a display, all displays, or a specific window. Returns exact image-to-screen coordinate mapping metadata plus the image. Image input checks the captured window at the target point. Use computer_background for covered controls.",
    {
      display: z
        .union([z.number().int().min(0), z.literal("all")])
        .optional()
        .describe('Display index (0-based) or "all" for the full virtual desktop. Defaults to primary display.'),
      windowId: z.string().optional().describe("Capture only this window ID (from computer_windows)."),
      windowTitle: z.string().optional().describe("Capture the first visible window whose title contains this text."),
      processName: z.string().optional().describe("Capture the first visible window whose process name contains this text."),
      format: z.enum(["jpeg", "png"]).optional().describe('Image format. Defaults to "jpeg" for fast, token-efficient capture.'),
      quality: z.number().int().min(10).max(100).optional().describe("JPEG quality (10-100). Default: 85."),
      maxWidth: z.number().int().min(320).max(3840).optional().describe("Max output image width (preserves aspect ratio). Default: 1280."),
      maxHeight: z.number().int().min(200).max(2160).optional().describe("Optional max output image height."),
      showCursor: z.boolean().optional().describe("Overlay a crosshair marker at the current cursor position. Default: true."),
      includeWindows: z.boolean().optional().describe("Also include the list of open visible windows in the metadata. Default: false."),
    },
    async (args) => {
      try {
        const target = args.windowId || args.windowTitle || args.processName
          ? await findMatchingWindow(driver, { windowId: args.windowId, title: args.windowTitle, processName: args.processName })
          : undefined;
        if (target) assertTargetWindowAllowed(policy, target);

        const shot = await driver.screenshot({
          display: args.display,
          windowId: target?.id,
          region: driver.platform === "linux" ? target?.bounds : undefined,
          format: args.format ?? "jpeg",
          quality: args.quality ?? 85,
          maxWidth: args.maxWidth ?? policy.defaultMaxWidth,
          maxHeight: args.maxHeight,
          showCursor: args.showCursor ?? true,
        });

        state.lastCapture = shot.mapping;
        state.captureWindow = target && structuredClone(target);
        if (!state.lastVirtualBounds) {
          const status = await driver.getStatus();
          state.lastVirtualBounds = status.virtualBounds;
        }

        const windows = args.includeWindows ? await driver.listWindows() : undefined;
        return formatScreenshotPayload(shot, { targetWindow: target }, windows);
      } catch (err) {
        return formatError(err);
      }
    },
  );

  // 3. computer_zoom
  server.tool(
    "computer_zoom",
    "Crop and capture a bounding box [x1, y1, x2, y2] at full native resolution (default PNG) to inspect tiny UI text, icons, or dense controls. Updates the active coordinate space to the zoomed region.",
    {
      x1: z.number().describe("Left coordinate of the zoom box."),
      y1: z.number().describe("Top coordinate of the zoom box."),
      x2: z.number().describe("Right coordinate of the zoom box."),
      y2: z.number().describe("Bottom coordinate of the zoom box."),
      coordSpace: CoordSpaceSchema.optional().describe('Coordinate space of [x1,y1,x2,y2]. Default: "image" (last screenshot).'),
      format: z.enum(["png", "jpeg"]).optional().describe('Image format. Default: "png" for sharp text.'),
      showCursor: z.boolean().optional().describe("Overlay cursor crosshair if inside region. Default: true."),
    },
    async (args) => {
      try {
        const vb = await resolveVirtualBounds(driver, state);
        const region = resolveZoomRegion(
          args.x1,
          args.y1,
          args.x2,
          args.y2,
          args.coordSpace ?? "image",
          state.lastCapture,
          vb,
        );

        const target = args.coordSpace !== "screen" ? state.captureWindow : undefined;
        if (target && !sameFrame(target, await refreshTarget(driver, policy, target))) {
          throw new Error("Captured window moved or resized. Take a new screenshot.");
        }
        const shot = await driver.screenshot({
          region,
          format: args.format ?? "png",
          maxWidth: 1600,
          showCursor: args.showCursor ?? true,
        });

        shot.mapping.label = `zoom:${region.x},${region.y},${region.width}x${region.height}`;
        state.lastCapture = shot.mapping;
        state.captureWindow = target;
        return formatScreenshotPayload(shot, { zoomedRegionScreen: region, targetWindow: target });
      } catch (err) {
        return formatError(err);
      }
    },
  );

  // 4. computer_mouse
  server.tool(
    "computer_mouse",
    'Control the native OS mouse cursor: move, click/left_click, right_click, middle_click, double_click, triple_click, down, up, drag, and scroll. Coordinates default to the last screenshot\'s image space (coordSpace="image") and are automatically DPI-scaled to physical screen pixels.',
    {
      action: z.enum([
        "move",
        "click",
        "left_click",
        "right_click",
        "middle_click",
        "double_click",
        "triple_click",
        "down",
        "up",
        "drag",
        "scroll",
      ]),
      x: z.number().optional().describe("Target X coordinate (image space by default)."),
      y: z.number().optional().describe("Target Y coordinate (image space by default)."),
      fromX: z.number().optional().describe("Start X coordinate for drag."),
      fromY: z.number().optional().describe("Start Y coordinate for drag."),
      toX: z.number().optional().describe("End X coordinate for drag."),
      toY: z.number().optional().describe("End Y coordinate for drag."),
      button: ButtonSchema.optional().describe('Mouse button ("left" | "right" | "middle").'),
      clickCount: z.number().int().min(1).max(5).optional().describe("Number of clicks for action='click'."),
      modifiers: z.array(ModifierSchema).optional().describe("Modifier keys to hold during click (e.g. ['ctrl'])."),
      smooth: z.boolean().optional().describe("Smoothly interpolate cursor movement for action='move'."),
      durationMs: z.number().int().min(10).max(5000).optional().describe("Duration in ms for smooth move or drag."),
      steps: z.number().int().min(4).max(100).optional().describe("Interpolation steps for drag."),
      deltaX: z.number().optional().describe("Horizontal scroll delta (positive = right)."),
      deltaY: z.number().optional().describe("Vertical scroll delta (positive = down, e.g. 360 = 3 notches down)."),
      direction: z.enum(["up", "down", "left", "right"]).optional().describe("Shorthand scroll direction."),
      amount: z.number().min(0.5).max(50).optional().describe("Shorthand scroll notches (default 3)."),
      coordSpace: CoordSpaceSchema.optional().describe('Coordinate space ("image" | "screen"). Default: "image".'),
      screenshotAfter: z.boolean().optional().describe("Capture and return a fresh screenshot after the action. Default: false."),
      afterDelayMs: z.number().int().min(0).max(5000).optional().describe("Delay before screenshotAfter (default: 250ms)."),
    },
    async (args) => {
      try {
        await checkSafetyBeforeInput(driver, policy);
        const vb = await resolveVirtualBounds(driver, state);
        await guardImageInput(args, vb);
        const space: CoordSpace = args.coordSpace ?? "image";

        const mapPt = (x?: number, y?: number) => {
          if (x === undefined && y === undefined) return undefined;
          if (x === undefined || y === undefined) {
            throw new Error("Both x and y must be provided together.");
          }
          return resolveToScreenPoint(x, y, space, state.lastCapture, vb);
        };

        let resultCursor: Point;
        let detail: Record<string, unknown> = { action: args.action, dryRun: policy.dryRun };

        switch (args.action) {
          case "move": {
            const pt = mapPt(args.x, args.y);
            if (!pt) throw new Error('action="move" requires x and y.');
            detail.target = pt;
            resultCursor = policy.dryRun
              ? pt.screen
              : await driver.mouseMove({
                  x: pt.screen.x,
                  y: pt.screen.y,
                  smooth: args.smooth,
                  durationMs: args.durationMs,
                });
            break;
          }
          case "click":
          case "left_click":
          case "right_click":
          case "middle_click":
          case "double_click":
          case "triple_click": {
            const pt = mapPt(args.x, args.y);
            const button: MouseButton =
              args.action === "right_click"
                ? "right"
                : args.action === "middle_click"
                  ? "middle"
                  : args.button ?? "left";
            const clickCount =
              args.action === "double_click"
                ? 2
                : args.action === "triple_click"
                  ? 3
                  : args.clickCount ?? 1;
            detail = { ...detail, button, clickCount, modifiers: args.modifiers ?? [], target: pt };
            resultCursor = policy.dryRun
              ? pt?.screen ?? (await driver.getCursorPosition())
              : await driver.mouseClick({
                  x: pt?.screen.x,
                  y: pt?.screen.y,
                  button,
                  clickCount,
                  modifiers: args.modifiers,
                });
            break;
          }
          case "down": {
            const pt = mapPt(args.x, args.y);
            detail = { ...detail, button: args.button ?? "left", target: pt };
            resultCursor = policy.dryRun
              ? pt?.screen ?? (await driver.getCursorPosition())
              : await driver.mouseDown({
                  button: args.button ?? "left",
                  x: pt?.screen.x,
                  y: pt?.screen.y,
                });
            break;
          }
          case "up": {
            const pt = mapPt(args.x, args.y);
            detail = { ...detail, button: args.button ?? "left", target: pt };
            resultCursor = policy.dryRun
              ? pt?.screen ?? (await driver.getCursorPosition())
              : await driver.mouseUp({
                  button: args.button ?? "left",
                  x: pt?.screen.x,
                  y: pt?.screen.y,
                });
            break;
          }
          case "drag": {
            if (
              args.fromX === undefined ||
              args.fromY === undefined ||
              args.toX === undefined ||
              args.toY === undefined
            ) {
              throw new Error('action="drag" requires fromX, fromY, toX, and toY.');
            }
            const fromPt = resolveToScreenPoint(args.fromX, args.fromY, space, state.lastCapture, vb);
            const toPt = resolveToScreenPoint(args.toX, args.toY, space, state.lastCapture, vb);
            detail = { ...detail, from: fromPt, to: toPt, button: args.button ?? "left" };
            resultCursor = policy.dryRun
              ? toPt.screen
              : await driver.mouseDrag({
                  fromX: fromPt.screen.x,
                  fromY: fromPt.screen.y,
                  toX: toPt.screen.x,
                  toY: toPt.screen.y,
                  button: args.button ?? "left",
                  durationMs: args.durationMs ?? 250,
                  steps: args.steps ?? 20,
                });
            break;
          }
          case "scroll": {
            const pt = mapPt(args.x, args.y);
            const deltas = computeScrollDeltas({
              deltaX: args.deltaX,
              deltaY: args.deltaY,
              direction: args.direction,
              amount: args.amount,
            });
            detail = { ...detail, ...deltas, target: pt };
            resultCursor = policy.dryRun
              ? pt?.screen ?? (await driver.getCursorPosition())
              : await driver.mouseScroll({
                  x: pt?.screen.x,
                  y: pt?.screen.y,
                  deltaX: deltas.deltaX,
                  deltaY: deltas.deltaY,
                });
            break;
          }
        }

        detail.cursor = resultCursor;

        if (args.screenshotAfter) {
          await sleep(args.afterDelayMs ?? 250);
          const shot = await driver.screenshot({
            display: state.lastCapture?.displayIndex ?? undefined,
            maxWidth: policy.defaultMaxWidth,
            showCursor: true,
          });
          state.lastCapture = shot.mapping;
          state.captureWindow = undefined;
          return formatScreenshotPayload(shot, { mouse: detail });
        }

        return {
          content: [{ type: "text", text: JSON.stringify(detail, null, 2) }],
        };
      } catch (err) {
        return formatError(err);
      }
    },
  );

  // 5. computer_keyboard
  server.tool(
    "computer_keyboard",
    'Control the native OS keyboard: type Unicode text (any layout), press keys or shortcut chords (e.g. "Return", "Escape", "ctrl+c", "ctrl+shift+p", "alt+tab", "win+r"), or hold/down/up keys.',
    {
      action: z.enum(["type", "press", "down", "up", "hold"]),
      text: z.string().optional().describe('Text to type for action="type".'),
      key: z.string().optional().describe('Key or chord for press/down/up/hold (e.g. "Return", "ctrl+a", "alt+F4").'),
      modifiers: z.array(ModifierSchema).optional().describe("Additional modifier keys to hold."),
      repeat: z.number().int().min(1).max(100).optional().describe('Repeat count for action="press". Default: 1.'),
      delayMs: z.number().int().min(0).max(1000).optional().describe("Delay in ms between typed characters or key repeats."),
      durationMs: z.number().int().min(10).max(10000).optional().describe('Hold duration in ms for action="hold". Default: 300.'),
      pressEnter: z.boolean().optional().describe('Press Enter after typing text for action="type".'),
      screenshotAfter: z.boolean().optional().describe("Capture and return a fresh screenshot after the action. Default: false."),
      afterDelayMs: z.number().int().min(0).max(5000).optional().describe("Delay before screenshotAfter (default: 250ms)."),
    },
    async (args) => {
      try {
        await checkSafetyBeforeInput(driver, policy);
        let detail: Record<string, unknown> = { action: args.action, dryRun: policy.dryRun };

        switch (args.action) {
          case "type": {
            if (args.text === undefined) {
              throw new Error('action="type" requires text.');
            }
            detail = { ...detail, length: args.text.length, pressEnter: Boolean(args.pressEnter) };
            if (!policy.dryRun) {
              await driver.typeText({
                text: args.text,
                delayMs: args.delayMs ?? 0,
                pressEnter: args.pressEnter ?? false,
              });
            }
            break;
          }
          case "press": {
            if (!args.key) throw new Error('action="press" requires key.');
            const chord = parseKeyChord(args.key, args.modifiers ?? []);
            detail = { ...detail, ...chord, repeat: args.repeat ?? 1 };
            if (!policy.dryRun) {
              await driver.keyPress({
                key: chord.key,
                modifiers: chord.modifiers,
                repeat: args.repeat ?? 1,
                delayMs: args.delayMs ?? 25,
              });
            }
            break;
          }
          case "down": {
            if (!args.key) throw new Error('action="down" requires key.');
            const chord = parseKeyChord(args.key);
            detail = { ...detail, key: chord.key };
            if (!policy.dryRun) await driver.keyDown(chord.key);
            break;
          }
          case "up": {
            if (!args.key) throw new Error('action="up" requires key.');
            const chord = parseKeyChord(args.key);
            detail = { ...detail, key: chord.key };
            if (!policy.dryRun) await driver.keyUp(chord.key);
            break;
          }
          case "hold": {
            if (!args.key) throw new Error('action="hold" requires key.');
            const chord = parseKeyChord(args.key);
            const durationMs = args.durationMs ?? 300;
            detail = { ...detail, key: chord.key, durationMs };
            if (!policy.dryRun) await driver.keyHold({ key: chord.key, durationMs });
            break;
          }
        }

        if (args.screenshotAfter) {
          await sleep(args.afterDelayMs ?? 250);
          const shot = await driver.screenshot({
            display: state.lastCapture?.displayIndex ?? undefined,
            maxWidth: policy.defaultMaxWidth,
            showCursor: true,
          });
          state.lastCapture = shot.mapping;
          state.captureWindow = undefined;
          return formatScreenshotPayload(shot, { keyboard: detail });
        }

        return {
          content: [{ type: "text", text: JSON.stringify(detail, null, 2) }],
        };
      } catch (err) {
        return formatError(err);
      }
    },
  );

  // 6. computer_batch
  const BatchStepSchema = z.discriminatedUnion("action", [
    z.object({
      action: z.literal("move"),
      x: z.number(),
      y: z.number(),
      smooth: z.boolean().optional(),
      coordSpace: CoordSpaceSchema.optional(),
    }),
    z.object({
      action: z.enum(["click", "double_click", "right_click"]),
      x: z.number().optional(),
      y: z.number().optional(),
      modifiers: z.array(ModifierSchema).optional(),
      coordSpace: CoordSpaceSchema.optional(),
    }),
    z.object({
      action: z.literal("drag"),
      fromX: z.number(),
      fromY: z.number(),
      toX: z.number(),
      toY: z.number(),
      durationMs: z.number().int().min(10).max(5000).optional(),
      coordSpace: CoordSpaceSchema.optional(),
    }),
    z.object({
      action: z.literal("scroll"),
      x: z.number().optional(),
      y: z.number().optional(),
      deltaX: z.number().optional(),
      deltaY: z.number().optional(),
      direction: z.enum(["up", "down", "left", "right"]).optional(),
      amount: z.number().min(0.5).max(50).optional(),
      coordSpace: CoordSpaceSchema.optional(),
    }),
    z.object({
      action: z.literal("type"),
      text: z.string(),
      pressEnter: z.boolean().optional(),
      delayMs: z.number().int().min(0).max(500).optional(),
    }),
    z.object({
      action: z.literal("press"),
      key: z.string(),
      modifiers: z.array(ModifierSchema).optional(),
      repeat: z.number().int().min(1).max(50).optional(),
    }),
    z.object({
      action: z.literal("wait"),
      ms: z.number().int().min(10).max(5000),
    }),
    z.object({
      action: z.literal("focus_window"),
      windowId: z.string().optional(),
      title: z.string().optional(),
      processName: z.string().optional(),
    }),
  ]);

  server.tool(
    "computer_batch",
    "Execute a sequence of up to 20 desktop actions (focus_window, move, click, double_click, right_click, drag, scroll, type, press, wait) in one fast call, optionally returning a closing screenshot. Ideal for multi-step UI flows like click field -> ctrl+a -> type -> Enter.",
    {
      steps: z.array(BatchStepSchema).min(1).max(policy.maxBatchSteps),
      screenshotAfter: z.boolean().optional().describe("Return a closing screenshot after the batch finishes. Default: true."),
      afterDelayMs: z.number().int().min(0).max(5000).optional().describe("Delay before the closing screenshot (default: 250ms)."),
    },
    async (args) => {
      const completed: Array<Record<string, unknown>> = [];
      try {
        if (args.steps.length > policy.maxBatchSteps) {
          throw new Error(`Batch exceeds maxBatchSteps (${policy.maxBatchSteps}).`);
        }

        const vb = await resolveVirtualBounds(driver, state);

        for (let i = 0; i < args.steps.length; i++) {
          const step = args.steps[i];
          if (step.action !== "wait" && step.action !== "focus_window") {
            await checkSafetyBeforeInput(driver, policy);
            if (step.action !== "type" && step.action !== "press") await guardImageInput(step, vb);
          }
          switch (step.action) {
            case "wait": {
              await sleep(step.ms);
              completed.push({ step: i, action: "wait", ms: step.ms });
              break;
            }
            case "focus_window": {
              const win = await findMatchingWindow(driver, {
                windowId: step.windowId,
                title: step.title,
                processName: step.processName,
              });
              assertTargetWindowAllowed(policy, win);
              if (!policy.dryRun) {
                await driver.focusWindow(win.id);
              }
              completed.push({ step: i, action: "focus_window", window: win.title, id: win.id });
              break;
            }
            case "move": {
              const pt = resolveToScreenPoint(step.x, step.y, step.coordSpace ?? "image", state.lastCapture, vb);
              if (!policy.dryRun) {
                await driver.mouseMove({ x: pt.screen.x, y: pt.screen.y, smooth: step.smooth });
              }
              completed.push({ step: i, action: "move", screen: pt.screen });
              break;
            }
            case "click":
            case "double_click":
            case "right_click": {
              const pt =
                step.x !== undefined && step.y !== undefined
                  ? resolveToScreenPoint(step.x, step.y, step.coordSpace ?? "image", state.lastCapture, vb)
                  : undefined;
              if (!policy.dryRun) {
                await driver.mouseClick({
                  x: pt?.screen.x,
                  y: pt?.screen.y,
                  button: step.action === "right_click" ? "right" : "left",
                  clickCount: step.action === "double_click" ? 2 : 1,
                  modifiers: step.modifiers,
                });
              }
              completed.push({ step: i, action: step.action, screen: pt?.screen });
              break;
            }
            case "drag": {
              const fromPt = resolveToScreenPoint(step.fromX, step.fromY, step.coordSpace ?? "image", state.lastCapture, vb);
              const toPt = resolveToScreenPoint(step.toX, step.toY, step.coordSpace ?? "image", state.lastCapture, vb);
              if (!policy.dryRun) {
                await driver.mouseDrag({
                  fromX: fromPt.screen.x,
                  fromY: fromPt.screen.y,
                  toX: toPt.screen.x,
                  toY: toPt.screen.y,
                  durationMs: step.durationMs ?? 250,
                });
              }
              completed.push({ step: i, action: "drag", from: fromPt.screen, to: toPt.screen });
              break;
            }
            case "scroll": {
              const pt =
                step.x !== undefined && step.y !== undefined
                  ? resolveToScreenPoint(step.x, step.y, step.coordSpace ?? "image", state.lastCapture, vb)
                  : undefined;
              const deltas = computeScrollDeltas({
                deltaX: step.deltaX,
                deltaY: step.deltaY,
                direction: step.direction,
                amount: step.amount,
              });
              if (!policy.dryRun) {
                await driver.mouseScroll({
                  x: pt?.screen.x,
                  y: pt?.screen.y,
                  deltaX: deltas.deltaX,
                  deltaY: deltas.deltaY,
                });
              }
              completed.push({ step: i, action: "scroll", ...deltas });
              break;
            }
            case "type": {
              if (!policy.dryRun) {
                await driver.typeText({
                  text: step.text,
                  delayMs: step.delayMs ?? 0,
                  pressEnter: step.pressEnter ?? false,
                });
              }
              completed.push({ step: i, action: "type", length: step.text.length });
              break;
            }
            case "press": {
              const chord = parseKeyChord(step.key, step.modifiers ?? []);
              if (!policy.dryRun) {
                await driver.keyPress({
                  key: chord.key,
                  modifiers: chord.modifiers,
                  repeat: step.repeat ?? 1,
                });
              }
              completed.push({ step: i, action: "press", ...chord });
              break;
            }
          }
        }

        if (args.screenshotAfter !== false) {
          await sleep(args.afterDelayMs ?? 250);
          const shot = await driver.screenshot({
            display: state.lastCapture?.displayIndex ?? undefined,
            maxWidth: policy.defaultMaxWidth,
            showCursor: true,
          });
          state.lastCapture = shot.mapping;
          state.captureWindow = undefined;
          return formatScreenshotPayload(shot, {
            batch: { dryRun: policy.dryRun, completedSteps: completed.length, steps: completed },
          });
        }

        return {
          content: [
            {
              type: "text",
              text: JSON.stringify(
                { dryRun: policy.dryRun, completedSteps: completed.length, steps: completed },
                null,
                2,
              ),
            },
          ],
        };
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        return {
          isError: true,
          structuredContent: { error: recovery(msg) },
          content: [
            {
              type: "text",
              text: JSON.stringify(
                {
                  error: msg,
                  completedBeforeError: completed,
                },
                null,
                2,
              ),
            },
          ],
        };
      }
    },
  );

  // 7. computer_windows
  server.tool(
    "computer_windows",
    "List, inspect, focus, minimize, maximize, restore, resize/move, close desktop windows, or launch an application.",
    {
      action: z.enum([
        "list",
        "active",
        "focus",
        "minimize",
        "maximize",
        "restore",
        "resize",
        "close",
        "launch",
      ]),
      windowId: z.string().optional().describe("Window ID from action='list'."),
      title: z.string().optional().describe("Case-insensitive window title substring to match."),
      processName: z.string().optional().describe("Case-insensitive process name substring to match."),
      x: z.number().int().optional().describe("New window X position for action='resize'."),
      y: z.number().int().optional().describe("New window Y position for action='resize'."),
      width: z.number().int().min(50).optional().describe("New window width for action='resize'."),
      height: z.number().int().min(50).optional().describe("New window height for action='resize'."),
      target: z.string().optional().describe('Application name, path, or URL for action="launch" (e.g. "notepad", "calc").'),
      args: z.array(z.string()).optional().describe('Optional command-line arguments for action="launch".'),
    },
    async (args) => {
      try {
        switch (args.action) {
          case "list": {
            const allWindows = await driver.listWindows();
            const hasFilter = Boolean(
              args.windowId?.trim() || args.title?.trim() || args.processName?.trim(),
            );
            const windows = hasFilter
              ? allWindows.filter((w) =>
                  matchesWindowFilters(w, {
                    windowId: args.windowId,
                    title: args.title,
                    processName: args.processName,
                  }),
                )
              : allWindows;
            const payload: Record<string, unknown> = { count: windows.length, windows };
            if (hasFilter) {
              payload.totalCount = allWindows.length;
            }
            return {
              content: [
                {
                  type: "text",
                  text: JSON.stringify(payload, null, 2),
                },
              ],
            };
          }
          case "active": {
            const active = await driver.getActiveWindow();
            return {
              content: [{ type: "text", text: JSON.stringify({ activeWindow: active }, null, 2) }],
            };
          }
          case "launch": {
            if (!args.target) throw new Error('action="launch" requires target.');
            if (policy.dryRun) {
              return {
                content: [
                  { type: "text", text: JSON.stringify({ dryRun: true, action: "launch", target: args.target }, null, 2) },
                ],
              };
            }
            const launched = await driver.launchApp({ target: args.target, args: args.args });
            return {
              content: [{ type: "text", text: JSON.stringify(launched, null, 2) }],
            };
          }
          default: {
            const targetWindow = await findMatchingWindow(driver, {
              windowId: args.windowId,
              title: args.title,
              processName: args.processName,
            });
            assertTargetWindowAllowed(policy, targetWindow);

            if (policy.dryRun) {
              return {
                content: [
                  {
                    type: "text",
                    text: JSON.stringify({ dryRun: true, action: args.action, window: targetWindow }, null, 2),
                  },
                ],
              };
            }

            if (args.action === "focus") {
              const updated = await driver.focusWindow(targetWindow.id);
              return { content: [{ type: "text", text: JSON.stringify({ focused: updated ?? targetWindow }, null, 2) }] };
            }
            if (args.action === "minimize") await driver.minimizeWindow(targetWindow.id);
            if (args.action === "maximize") await driver.maximizeWindow(targetWindow.id);
            if (args.action === "restore") await driver.restoreWindow(targetWindow.id);
            if (args.action === "close") await driver.closeWindow(targetWindow.id);
            if (args.action === "resize") {
              await driver.resizeWindow({
                id: targetWindow.id,
                x: args.x,
                y: args.y,
                width: args.width,
                height: args.height,
              });
            }

            return {
              content: [
                {
                  type: "text",
                  text: JSON.stringify({ ok: true, action: args.action, window: targetWindow }, null, 2),
                },
              ],
            };
          }
        }
      } catch (err) {
        return formatError(err);
      }
    },
  );

  // 8. computer_ui_tree
  server.tool(
    "computer_ui_tree",
    "Inspect the native OS accessibility / UI Automation tree of the active or specified window. Returns roles, labels, screen centers and image coordinates when the capture matches. Use diff for repeated reads. Password field values are automatically redacted.",
    {
      windowId: z.string().optional().describe("Target window ID. Defaults to active foreground window."),
      title: z.string().optional().describe("Match target window by title substring."),
      processName: z.string().optional().describe("Match target window by process name substring."),
      query: z.string().optional().describe("Filter elements containing this case-insensitive text in name, automationId, role, or value."),
      roles: z.array(z.string()).optional().describe('Filter by control roles (e.g. ["Button", "Edit", "MenuItem"]).'),
      maxDepth: z.number().int().min(1).max(15).optional().describe("Maximum accessibility tree depth. Default: 6."),
      maxElements: z.number().int().min(1).max(500).optional().describe("Maximum elements to return. Default: 150."),
      diff: z.boolean().optional().describe("Return added (+) and removed (-) lines since the last complete tree for this window and filters. First or truncated reads return a full snapshot."),
      includeOffscreen: z.boolean().optional().describe("Include offscreen elements. Default: false."),
    },
    async (args) => {
      try {
        const target = args.windowId || args.title || args.processName
          ? await findMatchingWindow(driver, args)
          : await driver.getActiveWindow();
        if (!target) throw new Error("No focused window. Use computer_windows to select one.");
        assertTargetWindowAllowed(policy, target);

        const options = {
          windowId: target.id,
          query: args.query,
          roles: args.roles,
          maxDepth: args.maxDepth ?? 6,
          maxElements: args.maxElements ?? 150,
          includeOffscreen: args.includeOffscreen ?? false,
        };
        const tree = await driver.getUiTree(options);
        checkObservation(tree.window, target);
        const compatible = !state.captureWindow || sameFrame(state.captureWindow, target);
        const rows: string[] = [];

        const lines: string[] = [];
        if (tree.window) {
          lines.push(
            `Window: "${tree.window.title}" (${tree.window.processName}, id=${tree.window.id}) @${tree.window.bounds.x},${tree.window.bounds.y} ${tree.window.bounds.width}x${tree.window.bounds.height}`,
          );
        }
        lines.push(`Elements (${tree.elements.length}${tree.truncated ? ", truncated" : ""}):`);

        for (const el of tree.elements) {
          const indent = "  ".repeat(Math.min(el.depth, 6));
          if (el.isPassword) {
            rows.push(indent + el.role + " [REDACTED] (password)");
            continue;
          }
          const namePart = el.name ? ` "${el.name}"` : "";
          const valPart = el.value !== undefined ? ` = "${el.value}"` : "";
          const idPart = el.automationId ? ` #${el.automationId}` : "";
          const flags: string[] = [];
          if (el.toggleState) flags.push("toggle=" + el.toggleState);
          if (!el.isEnabled) flags.push("disabled");
          if (el.isOffscreen) flags.push("offscreen");
          const flagPart = flags.length > 0 ? ` (${flags.join(",")})` : "";

          let coordPart = ` @screen:${el.center.x},${el.center.y}`;
          if (compatible && state.lastCapture) {
            const imgPt = screenPointToImage(el.center, state.lastCapture);
            if (
              imgPt.x >= 0 &&
              imgPt.y >= 0 &&
              imgPt.x <= state.lastCapture.imageWidth &&
              imgPt.y <= state.lastCapture.imageHeight
            ) {
              coordPart += ` @img:${imgPt.x},${imgPt.y}`;
            }
          }

          rows.push(
            `${indent}[${el.ref}] ${el.role}${namePart}${valPart}${idPart}${flagPart}${coordPart} ${el.bounds.width}x${el.bounds.height}`,
          );
        }

        const m = compatible && state.lastCapture;
        const frame = m ? [m.originX, m.originY, m.imageWidth, m.imageHeight, m.scaleX, m.scaleY] : null;
        const key = JSON.stringify([target.pid, target.processName, target.title, options, frame]);
        lines.push(...history.render(key, rows, tree.truncated, args.diff));
        return {
          content: [{ type: "text", text: lines.join("\n") }],
        };
      } catch (err) {
        return formatError(err);
      }
    },
  );

  // 9. computer_clipboard
  server.tool(
    "computer_clipboard",
    "Read or write plain text on the host system clipboard (useful for pasting long code or text cleanly without slow keystroke simulation).",
    {
      action: z.enum(["get", "set"]),
      text: z.string().optional().describe('Text to write to the clipboard when action="set".'),
    },
    async (args) => {
      try {
        if (args.action === "get") {
          const text = await driver.getClipboard();
          return {
            content: [{ type: "text", text: JSON.stringify({ length: text.length, text }, null, 2) }],
          };
        }
        if (args.text === undefined) {
          throw new Error('action="set" requires text.');
        }
        if (!policy.dryRun) {
          await driver.setClipboard(args.text);
        }
        return {
          content: [
            {
              type: "text",
              text: JSON.stringify({ ok: true, dryRun: policy.dryRun, length: args.text.length }, null, 2),
            },
          ],
        };
      } catch (err) {
        return formatError(err);
      }
    },
  );

  // 10. computer_wait
  server.tool(
    "computer_wait",
    "Wait a fixed delay or for a visible enabled accessible name. Targets windowId, then the last captured window, otherwise the foreground. Keeps the target for the closing screenshot. A timeout returns observed, the state it found.",
    {
      windowId: z.string().trim().min(1).optional().describe("Wait and capture this exact window without focusing it."),
      ms: z.number().int().min(50).max(10000).describe("Wait duration in milliseconds."),
      untilText: z.string().trim().min(1).max(200).optional().describe("Accessible name contains this text. ms becomes the timeout. No input is sent."),
      ...conditionFields,
      screenshotAfter: z.boolean().optional().describe("Return a fresh screenshot after waiting. Default: true."),
    },
    async (args) => {
      try {
        validateCondition(args);
        let target = args.windowId ? await findMatchingWindow(driver, { windowId: args.windowId }) : state.captureWindow;
        let result: Record<string, unknown> = { waitedMs: args.ms, windowId: target?.id };
        if (args.untilText) {
          result = await waitForCondition(driver, policy, args, args.ms, target);
        } else {
          await sleep(args.ms);
        }
        if (target) target = await refreshTarget(driver, policy, target);
        if (args.screenshotAfter !== false) {
          const shot = await driver.screenshot({
            windowId: target?.id,
            region: driver.platform === "linux" ? target?.bounds : undefined,
            display: target ? undefined : state.lastCapture?.displayIndex ?? undefined,
            maxWidth: policy.defaultMaxWidth,
            showCursor: true,
          });
          state.lastCapture = shot.mapping;
          state.captureWindow = target && structuredClone(target);
          return formatScreenshotPayload(shot, { ...result, targetWindow: target });
        }
        return {
          content: [{ type: "text", text: JSON.stringify(result, null, 2) }],
        };
      } catch (err) {
        return formatError(err);
      }
    },
  );

  registerBackgroundTool(server, driver, policy);
  return server;
}
