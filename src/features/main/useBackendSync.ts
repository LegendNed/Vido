import { useEffect } from "react";

import { commands } from "../../lib/tauri/commands";
import { useEvent } from "../../lib/tauri/events";
import { useApp } from "../../stores/app";
import { useUpdate } from "../update/updateStore";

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
  // Closing to the tray hides the window, then frees it shortly after.
  const flushPending = useApp((s) => s.flushPending);
  useEffect(() => {
    const onHide = () => {
      if (document.visibilityState === "hidden") flushPending();
    };
    document.addEventListener("visibilitychange", onHide);
    return () => {
      document.removeEventListener("visibilitychange", onHide);
    };
  }, [flushPending]);
  useEvent("capture-error", (i) => {
    notify(i.severity, i.message, i.hint);
  });
}
