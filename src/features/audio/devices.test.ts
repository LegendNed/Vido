import { describe, expect, it } from "vitest";

import type { AudioDeviceInfo, AudioSettings, AudioTrackSettings } from "../../lib/tauri/types";
import { syncDevices } from "./devices";

function track(o: Partial<AudioTrackSettings>): AudioTrackSettings {
  return {
    id: "t",
    kind: "microphone",
    name: "Mic",
    deviceId: null,
    deviceName: null,
    enabled: true,
    muted: false,
    volume: 1,
    gainDb: 0,
    mono: false,
    noiseSuppression: false,
    ...o,
  };
}

function audio(tracks: AudioTrackSettings[]): AudioSettings {
  return {
    sampleRate: 48000,
    codec: "aac",
    bitrateKbps: 160,
    tracks,
    mixedTrack: true,
    separateTracks: true,
  };
}

const dev = (id: string, name: string, kind: "input" | "output" = "input"): AudioDeviceInfo => ({
  id,
  name,
  kind,
  isDefault: false,
});

describe("syncDevices", () => {
  it("records the current name of a connected device", () => {
    const a = audio([track({ deviceId: "mic-1", deviceName: "Old name" })]);
    expect(syncDevices(a, [dev("mic-1", "Blue Yeti")])).toBe(true);
    expect(a.tracks[0]?.deviceName).toBe("Blue Yeti");
    expect(syncDevices(a, [dev("mic-1", "Blue Yeti")])).toBe(false);
  });

  it("follows a device replugged under a new id, matching its name", () => {
    const a = audio([track({ deviceId: "old-port", deviceName: "Blue Yeti" })]);
    expect(syncDevices(a, [dev("new-port", "blue yeti")])).toBe(true);
    expect(a.tracks[0]?.deviceId).toBe("new-port");
  });

  it("does not move a track onto an output, or onto a device another track uses", () => {
    const a = audio([
      track({ id: "a", deviceId: "gone", deviceName: "Headset" }),
      track({ id: "b", deviceId: "taken", deviceName: "Headset" }),
    ]);
    expect(syncDevices(a, [dev("taken", "Headset"), dev("out", "Headset", "output")])).toBe(false);
    expect(a.tracks[0]?.deviceId).toBe("gone");
  });

  it("leaves the Windows-default track alone", () => {
    const a = audio([track({ deviceId: null })]);
    expect(syncDevices(a, [dev("mic-1", "Mic")])).toBe(false);
    expect(a.tracks[0]?.deviceId).toBeNull();
  });
});
