import type { ModifierKey } from "./types.js";

export interface ParsedKeyChord {
  modifiers: ModifierKey[];
  key: string;
}

const MODIFIER_ALIASES: Record<string, ModifierKey> = {
  ctrl: "ctrl",
  control: "ctrl",
  ctl: "ctrl",
  shift: "shift",
  alt: "alt",
  option: "alt",
  opt: "alt",
  meta: "meta",
  cmd: "meta",
  command: "meta",
  win: "meta",
  windows: "meta",
  super: "meta",
  gui: "meta",
};

const KEY_ALIASES: Record<string, string> = {
  return: "Enter",
  enter: "Enter",
  kp_enter: "Enter",
  esc: "Escape",
  escape: "Escape",
  tab: "Tab",
  space: "Space",
  spacebar: "Space",
  " ": "Space",
  backspace: "Backspace",
  back: "Backspace",
  bs: "Backspace",
  del: "Delete",
  delete: "Delete",
  ins: "Insert",
  insert: "Insert",
  home: "Home",
  end: "End",
  pageup: "PageUp",
  page_up: "PageUp",
  pgup: "PageUp",
  prior: "PageUp",
  pagedown: "PageDown",
  page_down: "PageDown",
  pgdn: "PageDown",
  next: "PageDown",
  up: "ArrowUp",
  arrowup: "ArrowUp",
  down: "ArrowDown",
  arrowdown: "ArrowDown",
  left: "ArrowLeft",
  arrowleft: "ArrowLeft",
  right: "ArrowRight",
  arrowright: "ArrowRight",
  capslock: "CapsLock",
  caps_lock: "CapsLock",
  numlock: "NumLock",
  scrolllock: "ScrollLock",
  printscreen: "PrintScreen",
  print_screen: "PrintScreen",
  prtsc: "PrintScreen",
  pause: "Pause",
  menu: "ContextMenu",
  apps: "ContextMenu",
  contextmenu: "ContextMenu",
  plus: "+",
  minus: "-",
  equal: "=",
  equals: "=",
  comma: ",",
  period: ".",
  slash: "/",
  backslash: "\\",
  semicolon: ";",
  quote: "'",
  apostrophe: "'",
  grave: "`",
  backtick: "`",
  bracketleft: "[",
  bracketright: "]",
  volumeup: "VolumeUp",
  volumedown: "VolumeDown",
  volumemute: "VolumeMute",
  mediaplaypause: "MediaPlayPause",
  medianexttrack: "MediaNextTrack",
  mediaprevtrack: "MediaPrevTrack",
};

/**
 * Normalizes a single key token into a canonical key name (e.g. "Return" -> "Enter", "f5" -> "F5").
 */
export function normalizeKeyName(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) {
    throw new Error("Key name must not be empty.");
  }

  const lower = trimmed.toLowerCase();
  if (lower in MODIFIER_ALIASES) {
    return MODIFIER_ALIASES[lower];
  }
  if (lower in KEY_ALIASES) {
    return KEY_ALIASES[lower];
  }

  const fKey = /^f([1-9]|1[0-9]|2[0-4])$/i.exec(trimmed);
  if (fKey) {
    return `F${fKey[1]}`;
  }

  if (trimmed.length === 1) {
    return trimmed;
  }

  return trimmed;
}

/**
 * Parses a key chord like "ctrl+shift+s", "cmd+v", "Return", "alt+F4", or "ctrl++"
 * into deduplicated modifiers + primary normalized key.
 */
export function parseKeyChord(input: string, extraModifiers: ModifierKey[] = []): ParsedKeyChord {
  const trimmed = input.trim();
  if (!trimmed) {
    throw new Error("Key expression must not be empty.");
  }

  const modifiers = new Set<ModifierKey>(extraModifiers);

  // Special case: literal "+" key or chord ending with "++" like "ctrl++"
  if (trimmed === "+") {
    return { modifiers: [...modifiers], key: "+" };
  }

  const tokens: string[] = [];
  let remaining = trimmed;
  if (remaining.endsWith("++")) {
    remaining = remaining.slice(0, -2);
    if (remaining) {
      tokens.push(...remaining.split("+").filter(Boolean));
    }
    tokens.push("+");
  } else {
    tokens.push(...remaining.split("+").map((part) => part.trim()).filter(Boolean));
  }

  if (tokens.length === 0) {
    throw new Error(`Invalid key expression: "${input}".`);
  }

  const lastIndex = tokens.length - 1;
  for (let i = 0; i < lastIndex; i++) {
    const mod = MODIFIER_ALIASES[tokens[i].toLowerCase()];
    if (!mod) {
      throw new Error(
        `Unknown modifier "${tokens[i]}" in key chord "${input}". Supported modifiers: ctrl, shift, alt, meta/cmd/win.`,
      );
    }
    modifiers.add(mod);
  }

  const finalToken = tokens[lastIndex];
  const finalKey = normalizeKeyName(finalToken);

  // If the caller pressed a lone modifier (e.g. "win" or "ctrl"), keep it as key and don't double-hold it.
  if (finalKey === "ctrl" || finalKey === "shift" || finalKey === "alt" || finalKey === "meta") {
    modifiers.delete(finalKey);
  }

  return {
    modifiers: [...modifiers],
    key: finalKey,
  };
}
