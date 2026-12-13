import type { CaptureMapping, CoordSpace, Point, Rect } from "./types.js";

export interface MappedPoint {
  screen: Point;
  image?: Point;
  coordSpace: CoordSpace;
}

/**
 * Computes scaled output dimensions that preserve aspect ratio while fitting within maxWidth/maxHeight.
 * Never upscales images beyond their native source dimensions.
 */
export function computeScaledDimensions(
  sourceWidth: number,
  sourceHeight: number,
  maxWidth?: number,
  maxHeight?: number,
): { width: number; height: number; scaleX: number; scaleY: number } {
  if (sourceWidth <= 0 || sourceHeight <= 0) {
    throw new Error(`Invalid source dimensions: ${sourceWidth}x${sourceHeight}`);
  }

  let ratio = 1;
  if (maxWidth !== undefined && maxWidth > 0 && sourceWidth > maxWidth) {
    ratio = Math.min(ratio, maxWidth / sourceWidth);
  }
  if (maxHeight !== undefined && maxHeight > 0 && sourceHeight > maxHeight) {
    ratio = Math.min(ratio, maxHeight / sourceHeight);
  }

  const width = Math.max(1, Math.round(sourceWidth * ratio));
  const height = Math.max(1, Math.round(sourceHeight * ratio));

  return {
    width,
    height,
    scaleX: sourceWidth / width,
    scaleY: sourceHeight / height,
  };
}

/**
 * Maps a point from image space (relative to the last captured screenshot) or raw screen space
 * into absolute physical desktop pixel coordinates.
 */
export function resolveToScreenPoint(
  x: number,
  y: number,
  coordSpace: CoordSpace,
  lastCapture: CaptureMapping | null,
  virtualBounds: Rect,
): MappedPoint {
  if (!Number.isFinite(x) || !Number.isFinite(y)) {
    throw new Error(`Coordinates must be finite numbers, received (${x}, ${y}).`);
  }

  if (coordSpace === "screen") {
    const screen = { x: Math.round(x), y: Math.round(y) };
    assertWithinBounds(screen, virtualBounds, "screen");
    return {
      screen,
      image: lastCapture ? screenPointToImage(screen, lastCapture) : undefined,
      coordSpace,
    };
  }

  if (!lastCapture) {
    // No screenshot yet: fall back to screen coordinates with bounds validation.
    const screen = { x: Math.round(x), y: Math.round(y) };
    assertWithinBounds(screen, virtualBounds, "screen");
    return { screen, coordSpace: "screen" };
  }

  if (x < 0 || y < 0 || x > lastCapture.imageWidth || y > lastCapture.imageHeight) {
    throw new Error(
      `Image coordinate (${x}, ${y}) is outside the last screenshot bounds (${lastCapture.imageWidth}x${lastCapture.imageHeight}). Take a new computer_screenshot or pass coordSpace: "screen".`,
    );
  }

  // Clamp exact boundary pixel (e.g. x === imageWidth) to the last pixel of the source region.
  const clampedX = Math.min(x, lastCapture.imageWidth - 1);
  const clampedY = Math.min(y, lastCapture.imageHeight - 1);

  // Map center of image pixel into physical screen coordinates.
  const screenX = Math.round(lastCapture.originX + clampedX * lastCapture.scaleX);
  const screenY = Math.round(lastCapture.originY + clampedY * lastCapture.scaleY);

  const screen = clampToBounds({ x: screenX, y: screenY }, virtualBounds);
  return {
    screen,
    image: { x: Math.round(x), y: Math.round(y) },
    coordSpace: "image",
  };
}

/**
 * Converts a physical screen point back into the last screenshot's image space.
 */
export function screenPointToImage(point: Point, capture: CaptureMapping): Point {
  return {
    x: Math.round((point.x - capture.originX) / capture.scaleX),
    y: Math.round((point.y - capture.originY) / capture.scaleY),
  };
}

/**
 * Converts a physical screen rect into the last screenshot's image space.
 */
export function screenRectToImage(rect: Rect, capture: CaptureMapping): Rect {
  return {
    x: Math.round((rect.x - capture.originX) / capture.scaleX),
    y: Math.round((rect.y - capture.originY) / capture.scaleY),
    width: Math.max(1, Math.round(rect.width / capture.scaleX)),
    height: Math.max(1, Math.round(rect.height / capture.scaleY)),
  };
}

/**
 * Maps a zoom bounding box [x1, y1, x2, y2] in the last screenshot's image space
 * (or screen space) into a clamped physical screen Rect.
 */
export function resolveZoomRegion(
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  coordSpace: CoordSpace,
  lastCapture: CaptureMapping | null,
  virtualBounds: Rect,
): Rect {
  const left = Math.min(x1, x2);
  const top = Math.min(y1, y2);
  const right = Math.max(x1, x2);
  const bottom = Math.max(y1, y2);

  if (right - left < 4 || bottom - top < 4) {
    throw new Error(
      `Zoom region (${left},${top})->(${right},${bottom}) is too small; width and height must be at least 4 pixels.`,
    );
  }

  let screenLeft: number;
  let screenTop: number;
  let screenRight: number;
  let screenBottom: number;

  if (coordSpace === "image" && lastCapture) {
    screenLeft = Math.floor(lastCapture.originX + Math.max(0, left) * lastCapture.scaleX);
    screenTop = Math.floor(lastCapture.originY + Math.max(0, top) * lastCapture.scaleY);
    screenRight = Math.ceil(
      lastCapture.originX + Math.min(lastCapture.imageWidth, right) * lastCapture.scaleX,
    );
    screenBottom = Math.ceil(
      lastCapture.originY + Math.min(lastCapture.imageHeight, bottom) * lastCapture.scaleY,
    );
  } else {
    screenLeft = Math.floor(left);
    screenTop = Math.floor(top);
    screenRight = Math.ceil(right);
    screenBottom = Math.ceil(bottom);
  }

  const minX = virtualBounds.x;
  const minY = virtualBounds.y;
  const maxX = virtualBounds.x + virtualBounds.width;
  const maxY = virtualBounds.y + virtualBounds.height;

  const clampedLeft = Math.max(minX, Math.min(maxX - 1, screenLeft));
  const clampedTop = Math.max(minY, Math.min(maxY - 1, screenTop));
  const clampedRight = Math.max(clampedLeft + 1, Math.min(maxX, screenRight));
  const clampedBottom = Math.max(clampedTop + 1, Math.min(maxY, screenBottom));

  return {
    x: clampedLeft,
    y: clampedTop,
    width: clampedRight - clampedLeft,
    height: clampedBottom - clampedTop,
  };
}

export function assertWithinBounds(point: Point, bounds: Rect, label: string): void {
  const maxX = bounds.x + bounds.width - 1;
  const maxY = bounds.y + bounds.height - 1;
  if (point.x < bounds.x || point.x > maxX || point.y < bounds.y || point.y > maxY) {
    throw new Error(
      `${label} coordinate (${point.x}, ${point.y}) is outside desktop bounds [${bounds.x}..${maxX}, ${bounds.y}..${maxY}].`,
    );
  }
}

export function clampToBounds(point: Point, bounds: Rect): Point {
  const maxX = bounds.x + bounds.width - 1;
  const maxY = bounds.y + bounds.height - 1;
  return {
    x: Math.max(bounds.x, Math.min(maxX, point.x)),
    y: Math.max(bounds.y, Math.min(maxY, point.y)),
  };
}
