import { clamp } from "../../lib/format";
import type { CropRect } from "../../lib/tauri/types";
import { LIMITS } from "../../lib/limits";

/**
 * Smallest crop and blur areas the editor's handles allow. Larger than the backend's
 * minimums (`LIMITS.export.cropMinPx` / `blurMinPx`) so the handles stay usable.
 */
export const CROP_MIN_PX = Math.max(64, LIMITS.export.cropMinPx);
export const BLUR_MIN_PX = Math.max(16, LIMITS.export.blurMinPx);

/** Even, in-bounds and at least `min` px. */
export function normalizeCrop(c: CropRect, vw: number, vh: number, min = CROP_MIN_PX): CropRect {
  const width = clamp(Math.round(c.width / 2) * 2, min, vw);
  const height = clamp(Math.round(c.height / 2) * 2, min, vh);
  const x = clamp(Math.round(c.x / 2) * 2, 0, vw - width);
  const y = clamp(Math.round(c.y / 2) * 2, 0, vh - height);
  return { x, y, width, height };
}

/** Largest centered rect with aspect `ar` (w/h) inside the frame. */
export function aspectCrop(ar: number, vw: number, vh: number): CropRect {
  let w = vw;
  let h = Math.round(vw / ar);
  if (h > vh) {
    h = vh;
    w = Math.round(vh * ar);
  }
  return normalizeCrop({ x: (vw - w) / 2, y: (vh - h) / 2, width: w, height: h }, vw, vh);
}
