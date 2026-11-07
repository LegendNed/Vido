import { useEffect } from "react";
import { create } from "zustand";

import { commands } from "../../lib/tauri/commands";
import { useEvent } from "../../lib/tauri/events";
import { errorMessage, type AudioDeviceInfo } from "../../lib/tauri/types";
import { useApp } from "../../stores/app";
import { syncDevices } from "./devices";

/** The connected audio devices (`null` until listed; empty if listing failed). */
export const useDevices = create<{ devices: AudioDeviceInfo[] | null }>(() => ({
  devices: null,
}));

const setDevices = (devices: AudioDeviceInfo[]) => {
  useDevices.setState({ devices });
};

/**
 * Lists the audio devices and follows changes, and keeps the saved devices
 * current with them (names recorded, ids followed when a device comes back
 * under a new one). Runs in the main window, which lives for the whole session.
 */
export function useDeviceSync() {
  const settings = useApp((s) => s.settings);
  const update = useApp((s) => s.update);
  const notify = useApp((s) => s.notify);
  const devices = useDevices((s) => s.devices);

  useEffect(() => {
    commands.listAudioDevices().then(setDevices, (e: unknown) => {
      setDevices([]);
      notify("error", "Could not list audio devices", errorMessage(e));
    });
  }, [notify]);
  useEvent("audio-devices-changed", setDevices);

  useEffect(() => {
    if (!settings || !devices) return;
    if (!syncDevices(structuredClone(settings.audio), devices)) return;
    update(
      (d) => {
        syncDevices(d.audio, devices);
      },
      { immediate: true },
    );
  }, [settings, devices, update]);
}
