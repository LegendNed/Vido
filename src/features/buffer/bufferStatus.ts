import { useState } from "react";

import { formatTime } from "../../lib/format";
import { commands } from "../../lib/tauri/commands";
import { errorMessage, type BufferStatus } from "../../lib/tauri/types";
import { useApp } from "../../stores/app";

const STATE_LABELS: Record<BufferStatus["state"], string> = {
  stopped: "Buffer off",
  starting: "Starting",
  buffering: "Buffering",
  paused: "Paused",
  waiting: "Waiting for source",
  error: "Error",
};

/** What the buffer is doing, in a couple of words. */
export function bufferLabel(status: BufferStatus, onlyInGames: boolean): string {
  if (status.recording) return "Recording";
  if (status.state === "stopped" && onlyInGames) return "Waiting for a game";
  return STATE_LABELS[status.state];
}

/** The status dot: capturing (or recording), off, or anything in between. */
export function bufferTone(status: BufferStatus): "live" | "off" | "warn" {
  if (status.state === "buffering" || status.recording) return "live";
  return isStopped(status) ? "off" : "warn";
}

/** The buffer isn't running (it can be started). */
export const isStopped = (status: BufferStatus) =>
  status.state === "stopped" || status.state === "error";

/** The buffer's buttons: each runs one command, reports a failure, and sets `busy` meanwhile. */
export function useBufferActions() {
  const notify = useApp((s) => s.notify);
  const [busy, setBusy] = useState(false);
  const run = async (fn: () => Promise<unknown>) => {
    setBusy(true);
    try {
      await fn();
    } catch (e) {
      notify("error", "Action failed", errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  return {
    busy,
    start: () => void run(commands.startBuffer),
    stop: () => void run(commands.stopBuffer),
    pause: () => void run(commands.pauseBuffer),
    resume: () => void run(commands.resumeBuffer),
    toggleRecording: () => void run(commands.toggleRecording),
    save: () =>
      void run(async () => {
        const clip = await commands.saveClip();
        notify("info", `Clip saved (${formatTime(Math.round(clip.durationSec), 0)})`);
      }),
  };
}
