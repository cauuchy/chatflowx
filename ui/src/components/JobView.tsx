import { CompletionPanel } from "./CompletionPanel";
import { ProgressPanel } from "./ProgressPanel";
import { TrimPanel } from "./TrimPanel";
import type { ProgressEvent, VodPreview } from "../lib/tauri";
import type { TrimState } from "../lib/time";

export interface JobViewProps {
  vodInput: string;
  preview: VodPreview | null;
  outputPath: string;
  trim: TrimState;
  previewBusy: boolean;
  jobRunning: boolean;
  progress: ProgressEvent | null;
  completedPath: string | null;
  error: string;
  onVodInputChange: (value: string) => void;
  onOutputPathChange: (value: string) => void;
  onPickOutputPath: () => void;
  onTrimChange: (value: TrimState) => void;
  onFetchPreview: () => void;
  onStartJob: () => void;
  onCancelJob: () => void;
  onOpenFolder: () => void;
  onPlayOutput: () => void;
}

export function JobView({
  vodInput,
  preview,
  outputPath,
  trim,
  previewBusy,
  jobRunning,
  progress,
  completedPath,
  error,
  onVodInputChange,
  onOutputPathChange,
  onPickOutputPath,
  onTrimChange,
  onFetchPreview,
  onStartJob,
  onCancelJob,
  onOpenFolder,
  onPlayOutput,
}: JobViewProps) {
  const busy = previewBusy || jobRunning;

  return (
    <div className="job-view">
      <section className="job-block">
        <label className="field" htmlFor="vod-url">
          <span className="field-label">Twitch VOD</span>
          <div className="input-row">
            <input
              id="vod-url"
              data-testid="vod-input"
              value={vodInput}
              onChange={(e) => onVodInputChange(e.target.value)}
              placeholder="URL または ID — https://www.twitch.tv/videos/…"
              disabled={jobRunning}
            />
            <button
              type="button"
              className="btn btn-ghost"
              data-testid="fetch-preview"
              onClick={onFetchPreview}
              disabled={busy || !vodInput}
            >
              {previewBusy ? "取得中…" : "取得"}
            </button>
          </div>
        </label>

        {preview && (
          <div className="preview-strip" data-testid="preview-panel">
            {preview.thumbnail_url ? (
              <img
                className="preview-thumb"
                data-testid="preview-thumbnail"
                src={preview.thumbnail_url}
                alt=""
              />
            ) : (
              <div className="preview-thumb preview-thumb-fallback" aria-hidden="true" />
            )}
            <div className="preview-main">
              <span className="preview-title">{preview.title ?? "（タイトルなし）"}</span>
              <span className="preview-meta">
                {preview.streamer && <span>{preview.streamer}</span>}
                {preview.game && <span>{preview.game}</span>}
                {preview.length_seconds != null && (
                  <span>{formatDuration(preview.length_seconds)}</span>
                )}
                <span className="mono">#{preview.vod_id}</span>
              </span>
            </div>
          </div>
        )}
      </section>

      <section className="job-block job-block-compact">
        <label className="field" htmlFor="output-path">
          <span className="field-label">出力先</span>
          <div className="input-row">
            <input
              id="output-path"
              data-testid="output-path-input"
              value={outputPath}
              onChange={(e) => onOutputPathChange(e.target.value)}
              disabled={jobRunning}
              placeholder="output.mp4（フォルダのみの場合は末尾に付与）"
            />
            <button
              type="button"
              className="btn btn-ghost"
              data-testid="pick-output-path"
              onClick={onPickOutputPath}
              disabled={jobRunning}
            >
              参照…
            </button>
          </div>
        </label>

        {preview && (
          <TrimPanel
            value={trim}
            vodLengthSeconds={preview.length_seconds}
            disabled={jobRunning}
            onChange={onTrimChange}
          />
        )}

        <div className="action-row">
          <button
            type="button"
            className="btn btn-accent btn-wide"
            data-testid="start-job"
            onClick={onStartJob}
            disabled={busy || !preview}
          >
            動画を生成
          </button>
          {jobRunning && (
            <button
              type="button"
              className="btn btn-ghost"
              data-testid="cancel-job"
              onClick={onCancelJob}
            >
              キャンセル
            </button>
          )}
        </div>
      </section>

      {(jobRunning || progress) && (
        <ProgressPanel progress={progress} running={jobRunning} />
      )}

      {completedPath && (
        <CompletionPanel
          outputPath={completedPath}
          onOpenFolder={onOpenFolder}
          onPlay={onPlayOutput}
        />
      )}

      {error && (
        <p className="error-banner" data-testid="error-message" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}

function formatDuration(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds));
  const hh = Math.floor(total / 3600);
  const mm = Math.floor((total % 3600) / 60);
  const ss = total % 60;
  if (hh > 0) {
    return `${hh}:${String(mm).padStart(2, "0")}:${String(ss).padStart(2, "0")}`;
  }
  return `${mm}:${String(ss).padStart(2, "0")}`;
}
