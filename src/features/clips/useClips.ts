import { useCallback, useEffect, useState, useSyncExternalStore } from "react";

import { commands } from "../../lib/tauri/commands";
import { useEvent } from "../../lib/tauri/events";
import { errorMessage, type ClipInfo } from "../../lib/tauri/types";
import { useApp } from "../../stores/app";
import { shrinkRun } from "./shrink";

/**
 * The clips in the clips folder (`null` until listed), kept current as clips
 * change. While a shrink run replaces clips one by one, the list waits for it
 * to finish.
 */
export function useClips(): { clips: ClipInfo[] | null; reload: () => void } {
  const notify = useApp((s) => s.notify);
  const [clips, setClips] = useState<ClipInfo[] | null>(null);
  const [seq, setSeq] = useState(0);
  const reload = useCallback(() => {
    setSeq((n) => n + 1);
  }, []);
  const run = useSyncExternalStore(shrinkRun.subscribe, shrinkRun.get);
  const shrinking = run !== null && !run.done;

  useEffect(() => {
    if (shrinking) return;
    let alive = true;
    commands.listClips().then(
      (c) => {
        if (alive) setClips(c);
      },
      (e: unknown) => {
        if (!alive) return;
        notify("error", "Could not list clips", errorMessage(e));
        setClips([]);
      },
    );
    return () => {
      alive = false;
    };
  }, [seq, shrinking, notify]);
  useEvent("clips-changed", reload);
  return { clips, reload };
}
