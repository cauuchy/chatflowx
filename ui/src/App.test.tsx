import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import "./test/mocks/tauri";
import App from "./App";
import {
  mockCancelJob,
  mockFetchVodPreview,
  mockGetSettings,
  mockListenJobProgress,
  mockSaveSettings,
  mockStartJob,
} from "./test/mocks/tauri";

function latestProgressHandler(): ((event: import("./lib/tauri").ProgressEvent) => void) | undefined {
  const calls = mockListenJobProgress.mock.calls;
  return calls[calls.length - 1]?.[0];
}

describe("App UI acceptance", () => {
  afterEach(() => cleanup());

  beforeEach(() => {
    mockGetSettings.mockResolvedValue({
      download_threads: 4,
      ffmpeg_path: null,
      work_directory: null,
      oauth_token: null,
      font_family: "MS Gothic",
      font_size_px: 50,
      font_color: "#FFFFFF",
      comment_opacity: 1,
      scroll_traverse_seconds: 5,
      ng_words: "",
    });
    mockFetchVodPreview.mockResolvedValue({
      vod_id: 123,
      title: "Test Stream",
      streamer: "Tester",
      length_seconds: 3600,
      thumbnail_url: "https://example.com/thumb.jpg",
    });
  });

  it("UI-001: URL input and fetch button exist", () => {
    render(<App />);
    expect(screen.getByTestId("vod-input")).toBeInTheDocument();
    expect(screen.getByTestId("fetch-preview")).toBeInTheDocument();
  });

  it("UI-002: create button enabled after preview", async () => {
    render(<App />);
    fireEvent.change(screen.getByTestId("vod-input"), {
      target: { value: "123" },
    });
    fireEvent.click(screen.getByTestId("fetch-preview"));
    await waitFor(() => expect(screen.getByTestId("preview-panel")).toBeInTheDocument());
    expect(screen.getByTestId("preview-thumbnail")).toHaveAttribute(
      "src",
      "https://example.com/thumb.jpg",
    );
    expect(screen.getByTestId("start-job")).not.toBeDisabled();
  });

  it("UI-009: trim panel visible after preview and passes trim to startJob", async () => {
    mockStartJob.mockResolvedValue("job-trim");
    render(<App />);
    fireEvent.change(screen.getByTestId("vod-input"), { target: { value: "123" } });
    fireEvent.click(screen.getByTestId("fetch-preview"));
    await waitFor(() => expect(screen.getByTestId("trim-panel")).toBeInTheDocument());

    fireEvent.click(screen.getByTestId("trim-beginning-enabled"));
    fireEvent.change(screen.getByTestId("trim-beginning-input"), {
      target: { value: "00:01:00" },
    });
    fireEvent.click(screen.getByTestId("trim-ending-enabled"));
    fireEvent.change(screen.getByTestId("trim-ending-input"), {
      target: { value: "00:03:00" },
    });
    fireEvent.click(screen.getByTestId("start-job"));

    await waitFor(() =>
      expect(mockStartJob).toHaveBeenCalledWith({
        vod_input: "123",
        output_path: "output.mp4",
        vod_length_seconds: 3600,
        trim_beginning: 60,
        trim_ending: 180,
      }),
    );
  });

  it("UI-008: settings dialog shows FFmpeg and OAuth fields", () => {
    render(<App />);
    fireEvent.click(screen.getByTestId("open-settings"));
    expect(screen.getByTestId("settings-panel")).toBeInTheDocument();
    expect(screen.getByTestId("ffmpeg-path")).toBeInTheDocument();
    expect(screen.getByTestId("oauth-token")).toBeInTheDocument();
  });

  it("UI-010: OAuth token field is empty by default", async () => {
    render(<App />);
    fireEvent.click(screen.getByTestId("open-settings"));
    await waitFor(() =>
      expect(screen.getByTestId("oauth-token")).toHaveValue(""),
    );
  });

  it("UI-012: font settings show defaults", async () => {
    render(<App />);
    fireEvent.click(screen.getByTestId("open-settings"));
    await waitFor(() =>
      expect(screen.getByTestId("font-family")).toHaveValue("MS Gothic"),
    );
    expect(screen.getByTestId("font-size")).toHaveValue(50);
    expect(screen.getByTestId("font-color")).toHaveValue("#ffffff");
    expect(screen.getByTestId("scroll-traverse-seconds")).toHaveValue(5);
  });

  it("UI-013: switching to create tab saves settings draft", async () => {
    render(<App />);
    fireEvent.click(screen.getByTestId("open-settings"));
    await waitFor(() => expect(screen.getByTestId("settings-panel")).toBeInTheDocument());

    fireEvent.change(screen.getByTestId("ng-words"), { target: { value: "spam" } });
    fireEvent.click(screen.getByTestId("nav-create"));

    await waitFor(() =>
      expect(mockSaveSettings).toHaveBeenCalledWith(
        expect.objectContaining({ ng_words: "spam" }),
      ),
    );
  });

  it("UI-014: save button shows saved confirmation", async () => {
    render(<App />);
    fireEvent.click(screen.getByTestId("open-settings"));
    await waitFor(() => expect(screen.getByTestId("settings-save")).toBeInTheDocument());

    fireEvent.click(screen.getByTestId("settings-save"));

    await waitFor(() =>
      expect(screen.getByTestId("settings-save")).toHaveTextContent("✓ 保存しました"),
    );
  });

  it("UI-011: invalid OAuth prompt offers continue without token", async () => {
    const { emitOauthTokenPrompt } = await import("./test/mocks/tauri");
    const { mockRespondOauthPrompt } = await import("./test/mocks/tauri");
    render(<App />);
    emitOauthTokenPrompt("job-oauth");
    await waitFor(() =>
      expect(screen.getByTestId("confirm-dialog")).toBeInTheDocument(),
    );
    expect(screen.getByText("無効なOAuthトークンです。トークンなしで続行しますか？")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("confirm-dialog-yes"));
    expect(mockRespondOauthPrompt).toHaveBeenCalledWith("job-oauth", true);
  });
});

describe("ProgressPanel via App", () => {
  afterEach(() => cleanup());

  beforeEach(() => {
    mockGetSettings.mockResolvedValue({
      download_threads: 4,
      ffmpeg_path: null,
      work_directory: null,
      oauth_token: null,
      font_family: "MS Gothic",
      font_size_px: 50,
      font_color: "#FFFFFF",
      comment_opacity: 1,
      scroll_traverse_seconds: 5,
      ng_words: "",
    });
  });

  it("UI-003/004: independent video/chat bars and chat complete label", async () => {
    render(<App />);
    const handler = latestProgressHandler();
    expect(handler).toBeTypeOf("function");

    handler?.({
      job_id: "j1",
      phase: "fetch_parallel",
      overall_percent: 40,
      video_percent: 50,
      chat_percent: 100,
      render_percent: 0,
      composite_percent: 0,
      status_message: "downloading",
    });

    await waitFor(() => {
      const videoBar = screen.getByTestId("video-progress").querySelector(".progress-fill");
      const chatBar = screen.getByTestId("chat-progress").querySelector(".progress-fill");
      expect(videoBar).toHaveStyle({ width: "50%" });
      expect(chatBar).toHaveStyle({ width: "100%" });
    });

    expect(screen.getByTestId("chat-progress")).toHaveTextContent("完了");
  });

  it("UI-005: render row shows waiting then progress", async () => {
    mockStartJob.mockResolvedValue("j1");
    mockFetchVodPreview.mockResolvedValue({
      vod_id: 123,
      title: "Test",
    });
    render(<App />);
    fireEvent.change(screen.getByTestId("vod-input"), { target: { value: "123" } });
    fireEvent.click(screen.getByTestId("fetch-preview"));
    await waitFor(() => expect(screen.getByTestId("start-job")).not.toBeDisabled());
    fireEvent.click(screen.getByTestId("start-job"));
    await waitFor(() => expect(screen.getByTestId("cancel-job")).toBeInTheDocument());

    const handler = latestProgressHandler();

    handler?.({
      job_id: "j1",
      phase: "fetch_parallel",
      overall_percent: 35,
      video_percent: 100,
      chat_percent: 100,
      render_percent: 0,
      composite_percent: 0,
      status_message: "fetch done",
    });

    await waitFor(() =>
      expect(screen.getByTestId("render-status")).toHaveTextContent("待機中"),
    );

    handler?.({
      job_id: "j1",
      phase: "render_overlay",
      overall_percent: 60,
      video_percent: 100,
      chat_percent: 100,
      render_percent: 25,
      composite_percent: 0,
      status_message: "rendering",
    });

    await waitFor(() =>
      expect(screen.getByTestId("render-status")).toHaveTextContent("25%"),
    );
  });

  it("UI-006: cancel re-enables create button and clears progress", async () => {
    mockStartJob.mockResolvedValue("job-1");
    render(<App />);
    fireEvent.change(screen.getByTestId("vod-input"), { target: { value: "123" } });
    fireEvent.click(screen.getByTestId("fetch-preview"));
    await waitFor(() => expect(screen.getByTestId("start-job")).not.toBeDisabled());
    fireEvent.click(screen.getByTestId("start-job"));
    await waitFor(() => expect(screen.getByTestId("cancel-job")).toBeInTheDocument());

    const progressHandler = latestProgressHandler();
    progressHandler?.({
      job_id: "job-1",
      phase: "fetch_parallel",
      overall_percent: 10,
      video_percent: 20,
      chat_percent: 30,
      render_percent: 0,
      composite_percent: 0,
      status_message: "working",
    });
    await waitFor(() => expect(screen.getByTestId("progress-panel")).toBeInTheDocument());

    fireEvent.click(screen.getByTestId("cancel-job"));
    expect(mockCancelJob).toHaveBeenCalledWith("job-1");

    const { emitJobCancelled } = await import("./test/mocks/tauri");
    emitJobCancelled();
    await waitFor(() => {
      expect(screen.queryByTestId("progress-panel")).not.toBeInTheDocument();
      expect(screen.getByTestId("start-job")).not.toBeDisabled();
    });
  });
});
