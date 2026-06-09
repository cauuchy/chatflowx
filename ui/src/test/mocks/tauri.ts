import { vi } from "vitest";
import { DEFAULT_OUTPUT_FILENAME, resolveOutputPath } from "../../lib/outputPath";
import type { AppSettings, ProgressEvent, VodPreview } from "../../lib/tauri";

export const mockFetchVodPreview = vi.fn(
  async (_input: string): Promise<VodPreview> => ({
    vod_id: 0,
  }),
);
export const mockStartJob = vi.fn();
export const mockCancelJob = vi.fn();
export const mockListSystemFonts = vi.fn(async (): Promise<string[]> => [
  "MS Gothic",
  "Meiryo",
  "Yu Gothic UI",
]);
export const mockGetSettings = vi.fn(async (): Promise<AppSettings> => ({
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
}));
export const mockSaveSettings = vi.fn(async (_settings: AppSettings) => undefined);
export const mockOpenOutputFolder = vi.fn();
export const mockOpenOutputFile = vi.fn();
export const mockPickOutputPath = vi.fn(
  async (_currentPath?: string): Promise<string | null> => null,
);
export const mockValidateTrim = vi.fn(async (_request: unknown) => undefined);
export const mockListenJobProgress = vi.fn();
export const mockListenJobDone = vi.fn();
export const mockListenJobFailed = vi.fn();
export const mockListenJobCancelled = vi.fn();
export const mockListenOauthTokenPrompt = vi.fn();
export const mockRespondOauthPrompt = vi.fn();
export const mockNotifyVideoComplete = vi.fn(async (_outputPath: string) => undefined);
let cancelledHandler: (() => void) | undefined;
let oauthPromptHandler: ((event: { job_id: string }) => void) | undefined;

vi.mock("../../lib/tauri", () => ({
  fetchVodPreview: (input: string) => mockFetchVodPreview(input),
  startJob: (...args: unknown[]) => mockStartJob(...args),
  validateTrim: (request: unknown) => mockValidateTrim(request),
  cancelJob: (...args: unknown[]) => mockCancelJob(...args),
  getSettings: () => mockGetSettings(),
  listSystemFonts: () => mockListSystemFonts(),
  saveSettings: (settings: AppSettings) => mockSaveSettings(settings),
  respondOauthPrompt: (jobId: string, proceed: boolean) =>
    mockRespondOauthPrompt(jobId, proceed),
  openOutputFolder: (...args: unknown[]) => mockOpenOutputFolder(...args),
  openOutputFile: (...args: unknown[]) => mockOpenOutputFile(...args),
  notifyVideoComplete: (outputPath: string) => mockNotifyVideoComplete(outputPath),
  pickOutputPath: (currentPath?: string) => mockPickOutputPath(currentPath),
  resolveOutputPath,
  DEFAULT_OUTPUT_FILENAME,
  listenJobProgress: (handler: (e: ProgressEvent) => void) => {
    mockListenJobProgress(handler);
    return Promise.resolve(() => undefined);
  },
  listenJobDone: () => Promise.resolve(() => undefined),
  listenJobFailed: () => Promise.resolve(() => undefined),
  listenJobCancelled: (handler: () => void) => {
    cancelledHandler = handler;
    mockListenJobCancelled(handler);
    return Promise.resolve(() => undefined);
  },
  listenOauthTokenPrompt: (handler: (event: { job_id: string }) => void) => {
    oauthPromptHandler = handler;
    mockListenOauthTokenPrompt(handler);
    return Promise.resolve(() => undefined);
  },
}));

vi.mock("@tauri-apps/plugin-opener", () => ({
  openPath: vi.fn(),
}));

export function emitJobCancelled() {
  cancelledHandler?.();
}

export function emitOauthTokenPrompt(jobId: string) {
  oauthPromptHandler?.({ job_id: jobId });
}
