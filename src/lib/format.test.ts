import { describe, expect, it } from "vitest";

import {
  clamp,
  formatBytes,
  formatDuration,
  formatLength,
  formatTime,
  parseSizeMb,
} from "./format";

describe("formatTime", () => {
  it("formats minutes and seconds, with or without a fraction", () => {
    expect(formatTime(75.25)).toBe("1:15.25");
    expect(formatTime(75.25, 0)).toBe("1:15");
    expect(formatTime(5, 0)).toBe("0:05");
    expect(formatTime(3725, 0)).toBe("1:02:05");
  });

  it("treats negative and non-finite input as zero", () => {
    expect(formatTime(-3, 0)).toBe("0:00");
    expect(formatTime(Number.NaN, 0)).toBe("0:00");
  });
});

describe("formatDuration", () => {
  it("uses seconds under a minute", () => {
    expect(formatDuration(4.25)).toBe("4.3 s");
    expect(formatDuration(42)).toBe("42 s");
    expect(formatDuration(90)).toBe("1:30");
  });
});

describe("formatBytes", () => {
  it("uses decimal units with about three significant digits", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1_500)).toBe("1.50 KB");
    expect(formatBytes(71_000_000)).toBe("71.0 MB");
    expect(formatBytes(147_000_000)).toBe("147 MB");
    expect(formatBytes(2_500_000_000)).toBe("2.50 GB");
  });
});

describe("parseSizeMb", () => {
  it("reads common size spellings as megabytes", () => {
    expect(parseSizeMb("20 MB")).toBe(20);
    expect(parseSizeMb("8mb")).toBe(8);
    expect(parseSizeMb("25")).toBe(25);
    expect(parseSizeMb("1.5 GB")).toBe(1500);
    expect(parseSizeMb("500 KB")).toBe(0.5);
    expect(parseSizeMb("2,5 mb")).toBe(2.5);
  });

  it("rejects anything else", () => {
    expect(parseSizeMb("")).toBeNull();
    expect(parseSizeMb("0")).toBeNull();
    expect(parseSizeMb("-5 MB")).toBeNull();
    expect(parseSizeMb("10 parsecs")).toBeNull();
  });
});

describe("clamp", () => {
  it("keeps a value within bounds", () => {
    expect(clamp(5, 0, 1)).toBe(1);
    expect(clamp(-5, 0, 1)).toBe(0);
    expect(clamp(0.5, 0, 1)).toBe(0.5);
  });
});

describe("formatLength", () => {
  it("uses minutes only for whole minutes", () => {
    expect(formatLength(90)).toBe("90 s");
    expect(formatLength(120)).toBe("2 min");
    expect(formatLength(60, true)).toBe("1 minute");
    expect(formatLength(300, true)).toBe("5 minutes");
  });
});
