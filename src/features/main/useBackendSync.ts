import { useEffect } from "react";

import { commands } from "../../lib/tauri/commands";
import { useEvent } from "../../lib/tauri/events";
import { useApp } from "../../stores/app";
import { useUpdate } from "../update/updateStore";

/** Keeps the store in sync with backend events. */
export function useBackendSync() {
  const setStatus = useApp((s) => s.setStatus);
  const setSettings = useApp((s) => s.setSettingsFromBackend);
  const notify = useApp((s) => s.notify);
  const setPendingUpdate = useUpdate((s) => s.setPending);
  useEffect(() => {
    commands.getPendingUpdate().then(setPendingUpdate, () => undefined);
  }, [setPendingUpdate]);
  useEvent("buffer-status", setStatus);
  useEvent("settings-changed", setSettings);
  useEvent("update-available", setPendingUpdate);
  useEvent("capture-error", (i) => {
    notify(i.severity, i.message, i.hint);
  });
}
