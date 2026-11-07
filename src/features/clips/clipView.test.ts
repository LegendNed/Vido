import { describe, expect, it } from "vitest";

import type { ClipInfo } from "../../lib/tauri/types";
import { cardWidth, clipGame, dateGroup, GRID_STEPS, groupClips, sortClips } from "./clipView";

const ROOT = "C:\\Users\\me\\Videos\\Vido";
const DAY = 86_400_000;
const NOW = new Date(2026, 9, 27, 18, 0);

function clip(name: string, o: Partial<ClipInfo> = {}): ClipInfo {
  return {
    path: `${ROOT}\\${name}`,
    fileName: name.split("\\").pop() ?? name,
    sizeBytes: 1_000_000,
    modifiedMs: NOW.getTime(),
    durationSec: 30,
    width: 1920,
    height: 1080,
    fps: 60,
    videoCodec: "h264",
    container: "mp4",
    audioTracks: [],
    recordedMix: false,
    favorite: false,
    ...o,
  };
}

describe("dateGroup", () => {
  it("puts the last 7 days under This week", () => {
    expect(dateGroup(NOW.getTime(), NOW)).toBe("This week");
    expect(dateGroup(NOW.getTime() - DAY, NOW)).toBe("This week");
    expect(dateGroup(NOW.getTime() - 6 * DAY, NOW)).toBe("This week");
    expect(dateGroup(NOW.getTime() - 7 * DAY, NOW)).toBe("This month");
  });

  it("then this month, then the month's name", () => {
    expect(dateGroup(new Date(2026, 9, 2).getTime(), NOW)).toBe("This month");
    expect(dateGroup(new Date(2026, 7, 10).getTime(), NOW)).toMatch(/2026/);
  });
});

describe("clipGame", () => {
  it("is the folder directly under the clips folder", () => {
    expect(clipGame(`${ROOT}\\Deadlock\\a.mp4`, ROOT)).toBe("Deadlock");
    expect(clipGame(`${ROOT.toLowerCase()}\\Deadlock\\a.mp4`, ROOT)).toBe("Deadlock");
    expect(clipGame(`${ROOT}/Deadlock/a.mp4`, `${ROOT}\\`)).toBe("Deadlock");
  });

  it("is null for clips in the main folder or elsewhere", () => {
    expect(clipGame(`${ROOT}\\a.mp4`, ROOT)).toBeNull();
    expect(clipGame("D:\\Other\\Deadlock\\a.mp4", ROOT)).toBeNull();
    expect(clipGame(`${ROOT}\\Deadlock\\a.mp4`, undefined)).toBeNull();
  });
});

describe("sortClips", () => {
  const a = clip("a.mp4", { modifiedMs: 1, durationSec: 10, sizeBytes: 3 });
  const b = clip("b10.mp4", { modifiedMs: 3, durationSec: 30, sizeBytes: 1 });
  const c = clip("b9.mp4", { modifiedMs: 2, durationSec: 20, sizeBytes: 2 });

  it("orders by each key without changing the input", () => {
    const input = [a, b, c];
    expect(sortClips(input, "newest")).toEqual([b, c, a]);
    expect(sortClips(input, "oldest")).toEqual([a, c, b]);
    expect(sortClips(input, "longest")).toEqual([b, c, a]);
    expect(sortClips(input, "largest")).toEqual([a, c, b]);
    expect(input).toEqual([a, b, c]);
  });

  it("sorts names numerically (b9 before b10)", () => {
    expect(sortClips([a, b, c], "name").map((x) => x.fileName)).toEqual([
      "a.mp4",
      "b9.mp4",
      "b10.mp4",
    ]);
  });
});

describe("groupClips", () => {
  it("by game: in first-seen order, clips without a game last", () => {
    const clips = [
      clip("loose.mp4"),
      clip("CS2\\x.mp4"),
      clip("Deadlock\\y.mp4"),
      clip("CS2\\z.mp4"),
    ];
    const groups = groupClips(clips, "game", ROOT);
    expect(groups.map((g) => g.title)).toEqual(["CS2", "Deadlock", "Other clips"]);
    expect(groups[0]?.clips.map((c) => c.fileName)).toEqual(["x.mp4", "z.mp4"]);
  });

  it("none: one untitled group with everything", () => {
    const clips = [clip("a.mp4"), clip("b.mp4")];
    expect(groupClips(clips, "none", ROOT)).toEqual([{ title: null, clips }]);
  });

  it("by date: newest heading first, clips of one period together", () => {
    const old = clip("old.mp4", { modifiedMs: new Date(2025, 0, 5).getTime() });
    const today = clip("today.mp4", { modifiedMs: NOW.getTime() });
    const sunday = clip("sunday.mp4", { modifiedMs: NOW.getTime() - 2 * DAY });
    const groups = groupClips([old, today, sunday], "date", ROOT, NOW);
    expect(groups.map((g) => g.clips)).toEqual([[today, sunday], [old]]);
    expect(groups[0]?.title).toBe("This week");
  });
});

describe("cardWidth", () => {
  it("grows with each size step and stays within the available sizes", () => {
    const steps = Array.from({ length: GRID_STEPS }, (_, i) => cardWidth(i + 1));
    for (let i = 1; i < steps.length; i++) expect(steps[i]).toBeGreaterThan(steps[i - 1] ?? 0);
    expect(cardWidth(0)).toBe(cardWidth(1));
    expect(cardWidth(99)).toBe(cardWidth(GRID_STEPS));
  });
});
