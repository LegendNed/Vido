import { describe, expect, it } from "vitest";

import { containerFor, fits, withContainer } from "./containers";

describe("export containers", () => {
  it("WebM holds only AV1 + Opus; MP4 holds H.264 + AAC", () => {
    expect(fits("webm", "av1", "opus")).toBe(true);
    expect(fits("webm", "h264", "opus")).toBe(false);
    expect(fits("webm", "av1", "aac")).toBe(false);
    expect(fits("mp4", "h264", "aac")).toBe(true);
  });

  it("switching container keeps codecs it holds and replaces the rest", () => {
    expect(withContainer("webm", "h264", "aac")).toEqual({
      container: "webm",
      videoCodec: "av1",
      audioCodec: "opus",
    });
    expect(withContainer("mp4", "hevc", "opus")).toEqual({
      container: "mp4",
      videoCodec: "hevc",
      audioCodec: "opus",
    });
  });

  it("picking codecs keeps the container when it holds them, else moves to one that does", () => {
    expect(containerFor("webm", "av1", "opus")).toBe("webm");
    expect(containerFor("mkv", "av1", "opus")).toBe("mkv");
    const moved = containerFor("webm", "h264", "aac");
    expect(moved).not.toBe("webm");
    expect(fits(moved, "h264", "aac")).toBe(true);
  });
});
