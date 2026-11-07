import { Button } from "../../components/controls";
import { formatTime } from "../../lib/format";
import { cn } from "../../lib/utils";
import { useApp } from "../../stores/app";
import { bufferLabel, bufferTone, isStopped, useBufferActions } from "./bufferStatus";
import { useUpdate } from "../update/updateStore";

/**
 * Right side of the page header: buffer state and its buttons, then Save clip.
 * The state badge is left out while the full sidebar shows it (with the details).
 */
export function StatusBar() {
  const status = useApp((s) => s.status);
  const sidebar = useApp((s) => s.settings?.general.sidebar ?? "full");
  const pendingUpdate = useUpdate((s) => s.pending);
  const onlyInGames = useApp((s) => s.settings?.capture.bufferOnlyInGames ?? false);
  const setUpdateOpen = useUpdate((s) => s.setDialogOpen);
  const act = useBufferActions();
  const busy = act.busy;
  if (!status) return null;

  const live = status.state === "buffering";
  const tone = bufferTone(status);
  return (
    <div className="ml-auto flex min-w-0 items-center gap-1.5">
      {pendingUpdate && (
        <Button
          small
          icon="download"
          title={`Vido ${pendingUpdate.version} is available`}
          onClick={() => {
            setUpdateOpen(true);
          }}
        >
          Update
        </Button>
      )}
      {sidebar !== "full" && (
        <span className="mr-1 inline-flex items-center gap-2 whitespace-nowrap rounded-md border px-2.5 py-1 text-xs font-medium">
          <span
            className={cn(
              "size-2 rounded-full",
              tone === "live" ? "bg-rec" : tone === "off" ? "bg-muted-foreground/50" : "bg-warning",
            )}
          />
          {status.recording
            ? `REC ${formatTime(status.recording.elapsedSeconds, 0)}`
            : bufferLabel(status, onlyInGames)}
          {!status.recording && live && (
            <span className="font-normal text-muted-foreground">
              {Math.floor(status.bufferedSeconds)} s
            </span>
          )}
        </span>
      )}
      {isStopped(status) ? (
        <Button small icon="record" disabled={busy} onClick={act.start}>
          Start buffer
        </Button>
      ) : (
        <>
          <Button
            small
            icon={status.state === "paused" ? "bufferResume" : "bufferPause"}
            variant="ghost"
            disabled={busy || status.state === "starting"}
            title={status.state === "paused" ? "Resume buffer" : "Pause buffer"}
            onClick={status.state === "paused" ? act.resume : act.pause}
          />
          <Button
            small
            icon="bufferStop"
            variant="ghost"
            disabled={busy}
            title="Stop buffer"
            onClick={act.stop}
          />
          <Button
            small
            icon="record"
            variant="ghost"
            disabled={busy || !live}
            title={status.recording ? "Stop recording" : "Start manual recording"}
            onClick={act.toggleRecording}
          >
            {status.recording ? "Stop" : "Rec"}
          </Button>
        </>
      )}
      <Button
        small
        variant="primary"
        icon="save"
        disabled={busy || !status.canSave}
        title="Save everything in the buffer"
        onClick={act.save}
      >
        Save clip
      </Button>
    </div>
  );
}
