import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { save } from "@tauri-apps/plugin-dialog";
import { DEFAULT_OUTPUT_FILENAME, resolveOutputPath } from "./outputPath";

export interface VodPreview {
  vod_id: number;
  title?: string;
  streamer?: string;
  length_seconds?: number;
  game?: string;
  thumbnail_url?: string;
}

export interface AppSettings {
  download_threads: number;
  ffmpeg_path?: string | null;
  work_directory?: string | null;
  oauth_token?: string | null;
  font_family?: string | null;
  font_size_px?: number;
  font_color?: string;
  /** 0.0–1.0。テキスト・エモート・絵文字の描画透明度。 */
  comment_opacity?: number;
  scroll_traverse_seconds?: number;
  /** カンマ区切り。本文に含まれるコメントは描画しない。 */
  ng_words?: string;
}

/** 1920px 幅・180px/s と同じ流れ時間 */
export const DEFAULT_FONT_SIZE_PX = 50;
export const DEFAULT_SCROLL_TRAVERSE_SECONDS = 5;
export const DEFAULT_COMMENT_OPACITY = 1;

export interface ProgressEvent {
  job_id: string;
  phase: string;
  overall_percent: number;
  video_percent: number;
  chat_percent: number;
  render_percent: number;
  composite_percent: number;
  status_message: string;
}

export interface JobDoneEvent {
  job_id: string;
  output_path: string;
}

export interface JobFailedEvent {
  job_id: string;
  error: string;
}

export interface OauthTokenPromptEvent {
  job_id: string;
}

export interface StartJobRequest {
  vod_input: string;
  output_path: string;
  vod_length_seconds?: number | null;
  trim_beginning?: number | null;
  trim_ending?: number | null;
}

export interface ValidateTrimRequest {
  trim_beginning?: number | null;
  trim_ending?: number | null;
  vod_length_seconds?: number | null;
}

export async function fetchVodPreview(input: string): Promise<VodPreview> {
  return invoke<VodPreview>("fetch_vod_preview_cmd", { input });
}

export async function startJob(request: StartJobRequest): Promise<string> {
  return invoke<string>("start_job", { request });
}

export async function validateTrim(request: ValidateTrimRequest): Promise<void> {
  return invoke("validate_trim_cmd", { request });
}

export async function cancelJob(jobId: string): Promise<void> {
  return invoke("cancel_job_cmd", { jobId });
}

export async function getSettings(): Promise<AppSettings> {
  return invoke<AppSettings>("get_settings");
}

export async function saveSettings(settings: AppSettings): Promise<void> {
  return invoke("save_settings", { settings });
}

export async function listSystemFonts(): Promise<string[]> {
  return invoke<string[]>("list_system_fonts");
}

export async function respondOauthPrompt(
  jobId: string,
  proceed: boolean,
): Promise<void> {
  return invoke("respond_oauth_prompt", {
    request: { job_id: jobId, proceed },
  });
}

export async function openOutputFolder(path: string): Promise<void> {
  return invoke("open_output_folder", { path });
}

export async function openOutputFile(path: string): Promise<void> {
  return invoke("open_output_file", { path });
}

/** 動画作成完了時に OS 通知を表示する。 */
export async function notifyVideoComplete(outputPath: string): Promise<void> {
  await invoke("notify_video_complete", { outputPath });
}

export async function pickOutputPath(currentPath?: string): Promise<string | null> {
  const defaultPath = resolveOutputPath(currentPath ?? "");
  return save({
    defaultPath,
    filters: [{ name: "MP4 動画", extensions: ["mp4"] }],
  });
}

export { DEFAULT_OUTPUT_FILENAME, resolveOutputPath };

export function listenJobProgress(
  handler: (event: ProgressEvent) => void,
): Promise<UnlistenFn> {
  return listen<ProgressEvent>("job-progress", (e) => handler(e.payload));
}

export function listenJobDone(
  handler: (event: JobDoneEvent) => void,
): Promise<UnlistenFn> {
  return listen<JobDoneEvent>("job-done", (e) => handler(e.payload));
}

export function listenJobFailed(
  handler: (event: JobFailedEvent) => void,
): Promise<UnlistenFn> {
  return listen<JobFailedEvent>("job-failed", (e) => handler(e.payload));
}

export function listenJobCancelled(
  handler: (event: JobFailedEvent) => void,
): Promise<UnlistenFn> {
  return listen<JobFailedEvent>("job-cancelled", (e) => handler(e.payload));
}

export function listenOauthTokenPrompt(
  handler: (event: OauthTokenPromptEvent) => void,
): Promise<UnlistenFn> {
  return listen<OauthTokenPromptEvent>("oauth-token-prompt", (e) => handler(e.payload));
}
