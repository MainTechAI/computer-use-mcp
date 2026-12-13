import { describe, expect, it } from "vitest";

import { normalizeKeyName, parseKeyChord } from "../src/keys.js";

describe("keys", () => {
  it("normalizes common key aliases across platforms", () => {
    expect(normalizeKeyName("Return")).toBe("Enter");
    expect(normalizeKeyName("esc")).toBe("Escape");
    expect(normalizeKeyName("pgdn")).toBe("PageDown");
    expect(normalizeKeyName("up")).toBe("ArrowUp");
    expect(normalizeKeyName("f12")).toBe("F12");
    expect(normalizeKeyName("cmd")).toBe("meta");
    expect(normalizeKeyName("win")).toBe("meta");
  });

  it("parses shortcut chords and deduplicates modifiers", () => {
    expect(parseKeyChord("ctrl+shift+s")).toEqual({
      modifiers: ["ctrl", "shift"],
      key: "s",
    });

    expect(parseKeyChord("cmd+v", ["meta"])).toEqual({
      modifiers: ["meta"],
      key: "v",
    });

    expect(parseKeyChord("alt+F4")).toEqual({
      modifiers: ["alt"],
      key: "F4",
    });

    expect(parseKeyChord("ctrl++")).toEqual({
      modifiers: ["ctrl"],
      key: "+",
    });

    expect(parseKeyChord("+")).toEqual({
      modifiers: [],
      key: "+",
    });

    expect(parseKeyChord("win")).toEqual({
      modifiers: [],
      key: "meta",
    });
  });

  it("rejects invalid modifiers", () => {
    expect(() => parseKeyChord("banana+c")).toThrow(/Unknown modifier/);
  });
});
