import { describe, expect, it } from "vitest";

import type { CaptureSettings } from "../../lib/tauri/types";
import { activePreset, applyPreset, RECORDING_PRESETS } from "./recordingPresets";

function settings(): CaptureSettings {
  return {
    scale: "1080p",
    fps: 60,
    quality: "custom",
    customBitrateKbps: 12345,
  } as CaptureSettings;
}

describe("activePreset", () => {
  it("recognises every preset after it is applied", () => {
    for (const p of RECORDING_PRESETS) {
      const c = settings();
      applyPreset(c, p);
      expect(activePreset(c)).toBe(p.id);
    }
  });

  it("is custom once any of resolution, frame rate or bitrate changes", () => {
    const standard = RECORDING_PRESETS.find((p) => p.id === "standard");
    if (!standard) throw new Error("no standard preset");
    const changes: ((c: CaptureSettings) => void)[] = [
      (c) => (c.fps = 30),
      (c) => (c.scale = "720p"),
      (c) => (c.customBitrateKbps += 1000),
      (c) => (c.quality = "high"),
    ];
    for (const change of changes) {
      const c = settings();
      applyPreset(c, standard);
      change(c);
      expect(activePreset(c)).toBeNull();
    }
  });
});
