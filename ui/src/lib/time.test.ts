import { describe, expect, it } from "vitest";
import { formatTime, parseTimeInput, resolveTrimRequest } from "./time";

describe("parseTimeInput", () => {
  it("TRM-UI-001: parses seconds", () => {
    expect(parseTimeInput("90")).toBe(90);
  });

  it("TRM-UI-002: parses mm:ss", () => {
    expect(parseTimeInput("1:30")).toBe(90);
  });

  it("TRM-UI-003: parses hh:mm:ss", () => {
    expect(parseTimeInput("00:01:00")).toBe(60);
    expect(parseTimeInput("1:02:03")).toBe(3723);
  });

  it("TRM-UI-004: rejects invalid", () => {
    expect(parseTimeInput("")).toBeNull();
    expect(parseTimeInput("abc")).toBeNull();
    expect(parseTimeInput("1:99")).toBeNull();
  });
});

describe("formatTime", () => {
  it("formats as hh:mm:ss", () => {
    expect(formatTime(3723)).toBe("01:02:03");
  });
});

describe("resolveTrimRequest", () => {
  it("TRM-UI-005: passes 60-180 trim", () => {
    const result = resolveTrimRequest(
      {
        beginningEnabled: true,
        beginningText: "00:01:00",
        endingEnabled: true,
        endingText: "00:03:00",
      },
      3600,
    );
    expect(result.error).toBeUndefined();
    expect(result.trim_beginning).toBe(60);
    expect(result.trim_ending).toBe(180);
  });

  it("TRM-UI-006: disabled trims are omitted", () => {
    const result = resolveTrimRequest(
      {
        beginningEnabled: false,
        beginningText: "00:01:00",
        endingEnabled: false,
        endingText: "00:03:00",
      },
      3600,
    );
    expect(result.trim_beginning).toBeUndefined();
    expect(result.trim_ending).toBeUndefined();
  });

  it("TRM-UI-007: rejects beginning after ending", () => {
    const result = resolveTrimRequest(
      {
        beginningEnabled: true,
        beginningText: "00:03:00",
        endingEnabled: true,
        endingText: "00:01:00",
      },
      3600,
    );
    expect(result.error).toContain("前");
  });

  it("TRM-UI-008: rejects beyond vod length", () => {
    const result = resolveTrimRequest(
      {
        beginningEnabled: true,
        beginningText: "00:01:00",
        endingEnabled: true,
        endingText: "02:00:00",
      },
      3600,
    );
    expect(result.error).toContain("長さ");
  });
});
