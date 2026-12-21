export type PlatformName = "windows" | "macos" | "linux";

export type MouseButton = "left" | "right" | "middle";

export type ModifierKey = "ctrl" | "shift" | "alt" | "meta";

export type CoordSpace = "image" | "screen";

export type ImageFormat = "jpeg" | "png";

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Point {
  x: number;
  y: number;
}

export interface DisplayInfo {
  index: number;
  id: string;
  name: string;
  primary: boolean;
  bounds: Rect;
  workArea: Rect;
  scaleFactor: number;
}

export interface WindowInfo {
  id: string;
  pid: number;
  processName: string;
  title: string;
  bounds: Rect;
  isMinimized: boolean;
  isFocused: boolean;
}

export interface CaptureMapping {
  /** Origin of the captured region in physical desktop pixels. */
  originX: number;
  originY: number;
  /** Width/height of the captured region in physical desktop pixels before resizing. */
  sourceWidth: number;
  sourceHeight: number;
  /** Width/height of the returned image sent to the model. */
  imageWidth: number;
  imageHeight: number;
  /** Physical desktop pixels per 1 image pixel (sourceWidth / imageWidth). */
  scaleX: number;
  scaleY: number;
  /** Display index if a single display was captured, or null for virtual desktop/window/region. */
  displayIndex: number | null;
  /** Label describing what was captured (e.g. "display:0", "window:Notepad", "zoom"). */
  label: string;
  /** Unix timestamp (ms) when the screenshot was taken. */
  capturedAt: number;
}

export interface ScreenshotOptions {
  /** Capture a specific 0-based display index, or "all" for the virtual desktop. Defaults to primary display. */
  display?: number | "all";
  /** Capture a specific physical screen region (in physical pixels). */
  region?: Rect;
  /** Capture a specific window by id. */
  windowId?: string;
  /** Max output width in pixels (preserves aspect ratio). Default: 1280. */
  maxWidth?: number;
  /** Max output height in pixels (preserves aspect ratio). Optional. */
  maxHeight?: number;
  /** Output image format. Default: "jpeg". */
  format?: ImageFormat;
  /** JPEG quality (1-100). Default: 85. */
  quality?: number;
  /** Draw a high-contrast cursor marker at the current mouse position. Default: true. */
  showCursor?: boolean;
}

export interface ScreenshotResult {
  base64: string;
  mimeType: "image/jpeg" | "image/png";
  mapping: CaptureMapping;
  cursor: Point;
  activeWindow: WindowInfo | null;
}

export interface UiElementNode {
  ref: number;
  role: string;
  name: string;
  automationId?: string;
  value?: string;
  valueTruncated?: boolean;
  toggleState?: "On" | "Off" | "Indeterminate";
  isPassword?: boolean;
  isEnabled: boolean;
  isOffscreen: boolean;
  bounds: Rect;
  center: Point;
  depth: number;
}

export interface UiTreeOptions {
  windowId?: string;
  query?: string;
  roles?: string[];
  maxDepth?: number;
  maxElements?: number;
  includeOffscreen?: boolean;
  requireComplete?: boolean;
}

export interface UiTreeResult {
  window: WindowInfo | null;
  elements: UiElementNode[];
  truncated: boolean;
}

export interface PermissionStatus {
  screenCapture: "granted" | "denied" | "unknown" | "not_required";
  inputControl: "granted" | "denied" | "unknown" | "not_required";
  accessibility: "granted" | "denied" | "unknown" | "not_required";
  notes?: string;
}

export interface DriverStatus {
  platform: PlatformName;
  driverName: string;
  dpiAware: boolean;
  virtualBounds: Rect;
  displays: DisplayInfo[];
  cursor: Point;
  activeWindow: WindowInfo | null;
  permissions: PermissionStatus;
}

export interface MouseMoveOptions {
  x: number;
  y: number;
  smooth?: boolean;
  durationMs?: number;
}

export interface MouseClickOptions {
  x?: number;
  y?: number;
  button?: MouseButton;
  clickCount?: number;
  modifiers?: ModifierKey[];
  holdMs?: number;
}

export interface MouseButtonOptions {
  button?: MouseButton;
  x?: number;
  y?: number;
}

export interface MouseDragOptions {
  fromX: number;
  fromY: number;
  toX: number;
  toY: number;
  button?: MouseButton;
  durationMs?: number;
  steps?: number;
}

export interface MouseScrollOptions {
  x?: number;
  y?: number;
  deltaX?: number;
  deltaY?: number;
}

export interface KeyPressOptions {
  key: string;
  modifiers?: ModifierKey[];
  repeat?: number;
  delayMs?: number;
}

export interface KeyHoldOptions {
  key: string;
  durationMs: number;
}

export interface TypeTextOptions {
  text: string;
  delayMs?: number;
  pressEnter?: boolean;
}

export interface WindowResizeOptions {
  id: string;
  x?: number;
  y?: number;
  width?: number;
  height?: number;
}

export interface LaunchAppOptions {
  target: string;
  args?: string[];
}

export type BackgroundAction = "invoke" | "setValue" | "toggle" | "select";

export interface BackgroundControl {
  key: string;
  role: string;
  name: string;
  actions: BackgroundAction[];
  value?: string;
}

export interface BackgroundRequest {
  window: WindowInfo;
  action: "inspect" | BackgroundAction;
  query?: string;
  roles?: string[];
  offset?: number;
  maxControls?: number;
  key?: string;
  text?: string;
}

export interface BackgroundResult {
  controls?: BackgroundControl[];
  totalControls?: number;
  matchedControls?: number;
  truncated?: boolean;
}

export interface DesktopDriver {
  readonly platform: PlatformName;
  readonly driverName: string;

  getStatus(): Promise<DriverStatus>;
  getDisplays(): Promise<DisplayInfo[]>;
  getCursorPosition(): Promise<Point>;
  windowAtPoint?(point: Point): Promise<{ id: string | null }>;
  screenshot(options?: ScreenshotOptions): Promise<ScreenshotResult>;

  mouseMove(options: MouseMoveOptions): Promise<Point>;
  mouseClick(options: MouseClickOptions): Promise<Point>;
  mouseDown(options: MouseButtonOptions): Promise<Point>;
  mouseUp(options: MouseButtonOptions): Promise<Point>;
  mouseDrag(options: MouseDragOptions): Promise<Point>;
  mouseScroll(options: MouseScrollOptions): Promise<Point>;

  typeText(options: TypeTextOptions): Promise<void>;
  keyPress(options: KeyPressOptions): Promise<void>;
  keyDown(key: string): Promise<void>;
  keyUp(key: string): Promise<void>;
  keyHold(options: KeyHoldOptions): Promise<void>;

  listWindows(): Promise<WindowInfo[]>;
  getActiveWindow(): Promise<WindowInfo | null>;
  focusWindow(id: string): Promise<WindowInfo | null>;
  minimizeWindow(id: string): Promise<void>;
  maximizeWindow(id: string): Promise<void>;
  restoreWindow(id: string): Promise<void>;
  resizeWindow(options: WindowResizeOptions): Promise<void>;
  closeWindow(id: string): Promise<void>;
  launchApp(options: LaunchAppOptions): Promise<{ pid: number | null; target: string }>;

  getUiTree(options?: UiTreeOptions): Promise<UiTreeResult>;
  background(request: BackgroundRequest): Promise<BackgroundResult>;

  getClipboard(): Promise<string>;
  setClipboard(text: string): Promise<void>;

  dispose(): Promise<void>;
}
