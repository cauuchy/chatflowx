import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TrimPanel } from "./TrimPanel";

describe("TrimPanel", () => {
  afterEach(() => cleanup());
  it("UI-009: shows trim checkboxes after preview context", () => {
    render(
      <TrimPanel
        value={{
          beginningEnabled: false,
          beginningText: "00:00:00",
          endingEnabled: false,
          endingText: "00:00:00",
        }}
        vodLengthSeconds={3600}
        onChange={vi.fn()}
      />,
    );
    expect(screen.getByTestId("trim-panel")).toBeInTheDocument();
    expect(screen.getByTestId("trim-beginning-enabled")).toBeInTheDocument();
    expect(screen.getByTestId("trim-ending-enabled")).toBeInTheDocument();
  });

  it("UI-009: enables input when checkbox checked", () => {
    const onChange = vi.fn();
    render(
      <TrimPanel
        value={{
          beginningEnabled: false,
          beginningText: "00:01:00",
          endingEnabled: false,
          endingText: "00:00:00",
        }}
        onChange={onChange}
      />,
    );
    expect(screen.getByTestId("trim-beginning-input")).toBeDisabled();
    fireEvent.click(screen.getByTestId("trim-beginning-enabled"));
    expect(onChange).toHaveBeenCalledWith(
      expect.objectContaining({ beginningEnabled: true }),
    );
  });
});
