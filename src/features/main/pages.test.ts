import { describe, expect, it } from "vitest";

import { resolve } from "./pages";

describe("resolve", () => {
  it("sends library pages to themselves and settings groups to Settings", () => {
    expect(resolve("clips")).toEqual({ page: "clips" });
    expect(resolve("settings")).toEqual({ page: "settings" });
    expect(resolve("audio")).toEqual({ page: "settings", group: "audio" });
  });

  it("is null for unknown or missing ids", () => {
    expect(resolve("nope")).toBeNull();
    expect(resolve("")).toBeNull();
    expect(resolve(null)).toBeNull();
    expect(resolve(undefined)).toBeNull();
  });
});
