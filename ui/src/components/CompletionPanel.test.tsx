import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { CompletionPanel } from "./CompletionPanel";

describe("CompletionPanel", () => {
  it("UI-007: shows play and folder buttons", () => {
    const onOpenFolder = vi.fn();
    const onPlay = vi.fn();
    render(
      <CompletionPanel
        outputPath="C:\\out\\video.mp4"
        onOpenFolder={onOpenFolder}
        onPlay={onPlay}
      />,
    );

    expect(screen.getByTestId("completion-panel")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("play-output"));
    fireEvent.click(screen.getByTestId("open-folder"));
    expect(onPlay).toHaveBeenCalled();
    expect(onOpenFolder).toHaveBeenCalled();
  });
});
