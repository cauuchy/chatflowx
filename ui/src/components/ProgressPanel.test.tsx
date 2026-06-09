import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { ProgressPanel } from "./ProgressPanel";

describe("ProgressPanel", () => {
  it("UI-007 prerequisite: shows composite progress row", () => {
    render(
      <ProgressPanel
        running
        progress={{
          job_id: "j1",
          phase: "composite",
          overall_percent: 95,
          video_percent: 100,
          chat_percent: 100,
          render_percent: 100,
          composite_percent: 80,
          status_message: "compositing",
        }}
      />,
    );
    expect(screen.getByTestId("composite-progress")).toBeInTheDocument();
  });
});
