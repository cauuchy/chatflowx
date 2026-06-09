import type { TrimState } from "../lib/time";

export interface TrimPanelProps {
  value: TrimState;
  vodLengthSeconds?: number | null;
  disabled?: boolean;
  onChange: (next: TrimState) => void;
}

export function TrimPanel({ value, vodLengthSeconds, disabled, onChange }: TrimPanelProps) {
  return (
    <div className="trim-inline" data-testid="trim-panel">
      <span className="field-label trim-label">トリム</span>
      <div className="trim-pair">
        <label className="trim-chip">
          <input
            type="checkbox"
            data-testid="trim-beginning-enabled"
            checked={value.beginningEnabled}
            disabled={disabled}
            onChange={(e) =>
              onChange({ ...value, beginningEnabled: e.target.checked })
            }
          />
          <span>開始位置</span>
        </label>
        <input
          className="trim-time"
          data-testid="trim-beginning-input"
          value={value.beginningText}
          disabled={disabled || !value.beginningEnabled}
          placeholder="00:01:00"
          onChange={(e) => onChange({ ...value, beginningText: e.target.value })}
        />
        <label className="trim-chip">
          <input
            type="checkbox"
            data-testid="trim-ending-enabled"
            checked={value.endingEnabled}
            disabled={disabled}
            onChange={(e) => onChange({ ...value, endingEnabled: e.target.checked })}
          />
          <span>終了位置</span>
        </label>
        <input
          className="trim-time"
          data-testid="trim-ending-input"
          value={value.endingText}
          disabled={disabled || !value.endingEnabled}
          placeholder="00:03:00"
          onChange={(e) => onChange({ ...value, endingText: e.target.value })}
        />
        {vodLengthSeconds != null && (
          <span className="trim-duration mono">
            / {formatDuration(vodLengthSeconds)}
          </span>
        )}
      </div>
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
