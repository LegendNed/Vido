import { on } from "../../lib/tauri/events";
import {
  errorMessage,
  isAppError,
  type AppError,
  type ExportProgress,
  type ExportResult,
} from "../../lib/tauri/types";

export type ExportOutcome = { ok: true; result: ExportResult } | { ok: false; error: AppError };

/** A fresh export job id (the backend accepts up to 64 ASCII letters and digits). */
export const newJobId = () => crypto.randomUUID().replaceAll("-", "");

/**
 * Runs export job `jobId`, started by `start`, to its end. Failing to start counts
 * as a failed job.
 */
export async function runExport(
  jobId: string,
  start: (jobId: string) => Promise<unknown>,
  onProgress: (p: ExportProgress) => void,
): Promise<ExportOutcome> {
  let settle: (o: ExportOutcome) => void = () => {};
  const done = new Promise<ExportOutcome>((res) => {
    settle = res;
  });
  const offs = await Promise.all([
    on("export-progress", (p) => {
      if (p.jobId === jobId) onProgress(p);
    }),
    on("export-completed", (r) => {
      if (r.jobId === jobId) settle({ ok: true, result: r });
    }),
    on("export-failed", (f) => {
      if (f.jobId === jobId) settle({ ok: false, error: f.error });
    }),
  ]);
  try {
    await start(jobId);
  } catch (e) {
    settle({
      ok: false,
      error: isAppError(e) ? e : { code: "INTERNAL", message: errorMessage(e) },
    });
  }
  try {
    return await done;
  } finally {
    for (const off of offs) off();
  }
}
