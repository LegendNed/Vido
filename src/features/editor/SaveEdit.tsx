import { useEffect, useRef, useState } from "react";

import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Button, Progress } from "../../components/controls";
import { formatBytes } from "../../lib/format";
import { commands } from "../../lib/tauri/commands";
import { errorMessage, type ExportProgress, type SaveEditMode } from "../../lib/tauri/types";
import { useApp } from "../../stores/app";
import { newJobId, runExport, type ExportOutcome } from "../export/runExport";
import { buildRequest, type EditState } from "./model";

interface SaveJob {
  id: string;
  mode: SaveEditMode;
  progress: ExportProgress | null;
}

const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;

/**
 * The editor's save buttons (bottom of the export pane), both with the export
 * options: "Save" writes `<name>_edit.<ext>` next to the clip (or the "Save as…"
 * path), "Save & override" replaces the clip (the original goes to the Recycle
 * Bin). Both run as export jobs; progress and cancel replace the buttons.
 */
export function SaveActions({
  path,
  state,
  canOverride,
  release,
  restore,
  onReplaced,
  onSaved,
}: {
  path: string;
  state: EditState;
  /** Whether overriding would change the clip (edits, or a re-encoding preset). */
  canOverride: boolean;
  /** Lets go of the clip file (the preview may hold it) before it is replaced. */
  release: () => void;
  /** Reloads the preview after an override did not happen. */
  restore: () => void;
  /** The clip at `path` was replaced: reload it. */
  onReplaced: () => void;
  /** A copy was saved with these edits (they no longer count as unsaved). */
  onSaved: (saved: EditState) => void;
}) {
  const notify = useApp((s) => s.notify);
  /** The saved-clip notice's buttons. */
  const savedActions = (clip: string) => [
    { label: "Play", run: () => void commands.openClipExternal(clip) },
    {
      label: "Copy",
      run: () =>
        void commands.copyClip(clip).then(
          () => notify("info", "Clip copied", "Paste it anywhere with Ctrl+V."),
          (e: unknown) => notify("error", "Couldn't copy the clip", errorMessage(e)),
        ),
    },
    { label: "Open folder", run: () => void commands.revealClip(clip) },
  ];
  const [job, setJob] = useState<SaveJob | null>(null);
  const [confirming, setConfirming] = useState(false);
  // A save outlives a closed editor: its notice still shows, the editor isn't touched.
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const finish = (mode: SaveEditMode, submitted: EditState, o: ExportOutcome) => {
    if (mounted.current) setJob(null);
    if (o.ok) {
      if (mode === "override") {
        notify(
          "info",
          `Replaced ${fileName(path)}`,
          "The original is in the Recycle Bin.",
          savedActions(path),
        );
        if (mounted.current) onReplaced();
      } else {
        const out = o.result.outputPath;
        if (mounted.current) onSaved(submitted);
        notify(
          "info",
          `Saved ${fileName(out)}`,
          o.result.videoCopied
            ? "Saved without re-encoding."
            : o.result.overTarget
              ? `${formatBytes(o.result.sizeBytes)}: over the target size even after retrying.`
              : undefined,
          savedActions(out),
        );
      }
      return;
    }
    if (mode === "override" && mounted.current) restore();
    if (o.error.code !== "CANCELLED")
      notify(
        "error",
        mode === "override" ? "Save & override failed" : "Save failed",
        errorMessage(o.error),
      );
  };

  const start = async (mode: SaveEditMode) => {
    setConfirming(false);
    const submitted = state;
    // WebView2 may keep the file open while the preview has it loaded.
    if (mode === "override") release();
    const id = newJobId();
    setJob({ id, mode, progress: null });
    const o = await runExport(
      id,
      (jobId) => commands.saveEdit(buildRequest(path, submitted), mode, jobId),
      (progress) => {
        if (mounted.current) setJob({ id, mode, progress });
      },
    );
    finish(mode, submitted, o);
  };

  if (job) {
    const pct = Math.round(job.progress?.percent ?? 0);
    const finalizing = job.progress?.stage === "finalizing";
    return (
      <div className="save-progress" role="status">
        <span className="small muted">
          {finalizing ? "Replacing original…" : `Saving… ${pct}%`}
        </span>
        <Progress value={pct} />
        {!finalizing && (
          <Button small onClick={() => void commands.cancelExport(job.id)}>
            Cancel
          </Button>
        )}
      </div>
    );
  }

  return (
    <div className="save-actions">
      <Button
        variant="primary"
        icon="save"
        title="Save the edit as a new file next to this clip (…_edit)"
        onClick={() => void start("new")}
      >
        Save
      </Button>
      <Button
        variant="ghost"
        icon="refresh"
        disabled={!canOverride || state.gif}
        title={
          state.gif
            ? "A GIF is saved as a new file"
            : canOverride
              ? "Replace this clip with the edit (the original goes to the Recycle Bin)"
              : "No changes to save"
        }
        onClick={() => {
          setConfirming(true);
        }}
      >
        Save &amp; override
      </Button>
      {confirming && (
        <ConfirmDialog
          title={`Replace ${fileName(path)}?`}
          confirmLabel="Replace"
          onConfirm={() => void start("override")}
          onCancel={() => {
            setConfirming(false);
          }}
        >
          The original will be moved to the Recycle Bin.
        </ConfirmDialog>
      )}
    </div>
  );
}
