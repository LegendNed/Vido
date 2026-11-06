import { describe, expect, it } from "vitest";

import { recentDrops, type DropSample } from "./drops";

describe("recentDrops", () => {
  it("counts drops since the session started while the window isn't full", () => {
    const s: DropSample[] = [];
    expect(recentDrops(s, 0, 0, 60)).toBe(0);
    expect(recentDrops(s, 40, 10_000, 60)).toBe(40);
    expect(recentDrops(s, 150, 20_000, 60)).toBe(150);
  });

  it("forgets drops older than the window", () => {
    const s: DropSample[] = [];
    recentDrops(s, 0, 0, 60);
    recentDrops(s, 200, 5_000, 60); // a burst early on
    recentDrops(s, 200, 30_000, 60);
    // 70 s later the burst is outside the 60 s window.
    expect(recentDrops(s, 210, 70_000, 60)).toBe(10);
  });

  it("starts over when the total goes down (a new capture session)", () => {
    const s: DropSample[] = [];
    recentDrops(s, 500, 0, 60);
    expect(recentDrops(s, 3, 1_000, 60)).toBe(0);
    expect(recentDrops(s, 8, 2_000, 60)).toBe(5);
  });
});
