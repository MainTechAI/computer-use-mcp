import { describe, expect, it } from "vitest";

import {
  computeScaledDimensions,
  resolveToScreenPoint,
  resolveZoomRegion,
  screenPointToImage,
  screenRectToImage,
} from "../src/coordinates.js";
import type { CaptureMapping, Rect } from "../src/types.js";

describe("coordinates", () => {
  it("scales high-res displays down while preserving aspect ratio and never upscales", () => {
    const down = computeScaledDimensions(1920, 1080, 1280);
    expect(down.width).toBe(1280);
    expect(down.height).toBe(720);
    expect(down.scaleX).toBeCloseTo(1.5, 5);
    expect(down.scaleY).toBeCloseTo(1.5, 5);

    const small = computeScaledDimensions(800, 600, 1280);
    expect(small.width).toBe(800);
    expect(small.height).toBe(600);
    expect(small.scaleX).toBe(1);
    expect(small.scaleY).toBe(1);
  });

  it("maps scaled image coordinates to physical screen coordinates including negative multi-monitor offsets", () => {
    const capture: CaptureMapping = {
      originX: -1920,
      originY: 0,
      sourceWidth: 1920,
      sourceHeight: 1080,
      imageWidth: 1280,
      imageHeight: 720,
      scaleX: 1.5,
      scaleY: 1.5,
      displayIndex: 1,
      label: "display:1",
      capturedAt: Date.now(),
    };
    const virtualBounds: Rect = { x: -1920, y: 0, width: 3840, height: 1080 };

    const mapped = resolveToScreenPoint(640, 360, "image", capture, virtualBounds);
    expect(mapped.screen).toEqual({ x: -960, y: 540 });
    expect(mapped.image).toEqual({ x: 640, y: 360 });
    expect(mapped.coordSpace).toBe("image");

    const back = screenPointToImage(mapped.screen, capture);
    expect(back).toEqual({ x: 640, y: 360 });
  });

  it("rejects out-of-bounds image or screen coordinates", () => {
    const capture: CaptureMapping = {
      originX: 0,
      originY: 0,
      sourceWidth: 1920,
      sourceHeight: 1080,
      imageWidth: 1280,
      imageHeight: 720,
      scaleX: 1.5,
      scaleY: 1.5,
      displayIndex: 0,
      label: "display:0",
      capturedAt: Date.now(),
    };
    const virtualBounds: Rect = { x: 0, y: 0, width: 1920, height: 1080 };

    expect(() => resolveToScreenPoint(1400, 200, "image", capture, virtualBounds)).toThrow(
      /outside the last screenshot bounds/,
    );
    expect(() => resolveToScreenPoint(2000, 200, "screen", capture, virtualBounds)).toThrow(
      /outside desktop bounds/,
    );
  });

  it("resolves zoom bounding boxes from image coordinates into clamped physical screen regions", () => {
    const capture: CaptureMapping = {
      originX: 0,
      originY: 0,
      sourceWidth: 1920,
      sourceHeight: 1080,
      imageWidth: 1280,
      imageHeight: 720,
      scaleX: 1.5,
      scaleY: 1.5,
      displayIndex: 0,
      label: "display:0",
      capturedAt: Date.now(),
    };
    const virtualBounds: Rect = { x: 0, y: 0, width: 1920, height: 1080 };

    // Intentionally reversed corners (x2 < x1) should normalize cleanly
    const region = resolveZoomRegion(300, 200, 100, 100, "image", capture, virtualBounds);
    expect(region).toEqual({ x: 150, y: 150, width: 300, height: 150 });

    const imgRect = screenRectToImage(region, capture);
    expect(imgRect).toEqual({ x: 100, y: 100, width: 200, height: 100 });
  });
});
