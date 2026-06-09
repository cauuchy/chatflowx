import { describe, expect, it } from "vitest";
import { DEFAULT_OUTPUT_FILENAME, resolveOutputPath } from "./outputPath";

describe("resolveOutputPath", () => {
  it("returns default filename when empty", () => {
    expect(resolveOutputPath("")).toBe(DEFAULT_OUTPUT_FILENAME);
    expect(resolveOutputPath("   ")).toBe(DEFAULT_OUTPUT_FILENAME);
  });

  it("keeps explicit file paths", () => {
    expect(resolveOutputPath("video.mp4")).toBe("video.mp4");
    expect(resolveOutputPath("C:\\Videos\\clip.mp4")).toBe("C:\\Videos\\clip.mp4");
  });

  it("appends default filename to directory paths", () => {
    expect(resolveOutputPath("C:\\Videos")).toBe("C:\\Videos\\output.mp4");
    expect(resolveOutputPath("C:\\Videos\\")).toBe("C:\\Videos\\output.mp4");
    expect(resolveOutputPath("/home/user/videos/")).toBe("/home/user/videos/output.mp4");
  });
});
