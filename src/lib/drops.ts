// Recent dropped frames from the buffer status's running total.

export interface DropSample {
  /** Milliseconds (any monotonic clock). */
  t: number;
  total: number;
}

/**
 * Records `total` at time `now` in `samples` (mutated) and returns how many
 * frames were dropped in the last `windowSec` seconds. The newest sample at or
 * before the window's start is kept as the baseline; a smaller total than the
 * last one means a new capture session, which starts the count over.
 */
export function recentDrops(
  samples: DropSample[],
  total: number,
  now: number,
  windowSec: number,
): number {
  const last = samples.at(-1);
  if (last && total < last.total) samples.length = 0;
  samples.push({ t: now, total });
  const start = now - windowSec * 1000;
  while (samples.length > 1 && (samples[1]?.t ?? now) <= start) samples.shift();
  return total - (samples[0]?.total ?? total);
}
