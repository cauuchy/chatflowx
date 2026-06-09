import type { ProgressEvent } from "../lib/tauri";

export interface ProgressPanelProps {
  progress: ProgressEvent | null;
  running: boolean;
}

function barLabel(percent: number, running: boolean, doneAtFetchEnd: boolean): string {
  if (percent >= 100) return "完了";
  if (running) return `${Math.round(percent)}%`;
  if (doneAtFetchEnd) return "待機中";
  return "—";
}

export function ProgressPanel({ progress, running }: ProgressPanelProps) {
  const video = progress?.video_percent ?? 0;
  const chat = progress?.chat_percent ?? 0;
  const render = progress?.render_percent ?? 0;
  const composite = progress?.composite_percent ?? 0;
  const overall = progress?.overall_percent ?? 0;
  const phase = progress?.phase ?? "";

  const fetchDone = video >= 100 && chat >= 100;
  const renderStarted = phase === "render_overlay" || phase === "composite" || render > 0;

  return (
    <section className="progress-block" data-testid="progress-panel">
      <div className="progress-head">
        <span className="field-label">進捗</span>
        <span className="progress-overall-pct mono">{Math.round(overall)}%</span>
      </div>
      <div className="progress-track progress-track-main">
        <div className="progress-fill progress-fill-main" style={{ width: `${overall}%` }} />
      </div>

      <div className="progress-grid">
        <div className="progress-item" data-testid="video-progress">
          <span>動画</span>
          <div className="progress-track">
            <div className="progress-fill" style={{ width: `${video}%` }} />
          </div>
          <span className="mono">{barLabel(video, running && phase === "fetch_parallel", false)}</span>
        </div>

        <div className="progress-item" data-testid="chat-progress">
          <span>チャット</span>
          <div className="progress-track">
            <div className="progress-fill" style={{ width: `${chat}%` }} />
          </div>
          <span className="mono">{barLabel(chat, running && phase === "fetch_parallel", false)}</span>
        </div>

        <div className="progress-item" data-testid="render-progress">
          <span>レンダ</span>
          <div className="progress-track">
            <div className="progress-fill" style={{ width: `${render}%` }} />
          </div>
          <span className="mono" data-testid="render-status">
            {renderStarted
              ? barLabel(render, running && phase === "render_overlay", false)
              : fetchDone && running
                ? "待機中"
                : barLabel(render, false, false)}
          </span>
        </div>

        <div className="progress-item" data-testid="composite-progress">
          <span>合成</span>
          <div className="progress-track">
            <div className="progress-fill" style={{ width: `${composite}%` }} />
          </div>
          <span className="mono">{barLabel(composite, running && phase === "composite", false)}</span>
        </div>
      </div>

      {progress?.status_message && (
        <p className="progress-status-msg" data-testid="status-message">
          {progress.status_message}
        </p>
      )}
    </section>
  );
}
