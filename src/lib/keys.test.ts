import { describe, expect, it } from "vitest";

import { captureKey } from "./keys";

function key(code: string, mods: Partial<KeyboardEvent> = {}): KeyboardEvent {
  return {
    code,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    metaKey: false,
    ...mods,
  } as KeyboardEvent;
}

describe("captureKey", () => {
  it("builds an accelerator from the physical key and modifiers", () => {
    expect(captureKey(key("KeyS", { altKey: true, ctrlKey: true }))).toEqual({
      kind: "complete",
      accelerator: "Ctrl+Alt+S",
    });
    expect(captureKey(key("F9"))).toEqual({ kind: "complete", accelerator: "F9" });
    expect(captureKey(key("Digit1", { shiftKey: true }))).toEqual({
      kind: "complete",
      accelerator: "Shift+1",
    });
    expect(captureKey(key("ArrowUp", { metaKey: true }))).toEqual({
      kind: "complete",
      accelerator: "Win+Up",
    });
  });

  it("waits while only modifiers are held", () => {
    expect(captureKey(key("ShiftLeft", { ctrlKey: true, shiftKey: true }))).toEqual({
      kind: "modifiers-only",
      preview: "Ctrl+Shift",
    });
  });

  it("rejects keys the hotkey parser does not know", () => {
    expect(captureKey(key("F25"))).toEqual({ kind: "unsupported" });
    expect(captureKey(key("IntlBackslash"))).toEqual({ kind: "unsupported" });
  });
});
