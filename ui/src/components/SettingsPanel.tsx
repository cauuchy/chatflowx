import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  DEFAULT_COMMENT_OPACITY,
  DEFAULT_FONT_SIZE_PX,
  DEFAULT_SCROLL_TRAVERSE_SECONDS,
  listSystemFonts,
  type AppSettings,
} from "../lib/tauri";

const MIN_SCROLL_TRAVERSE_SECONDS = 1;
const MAX_SCROLL_TRAVERSE_SECONDS = 96;

export interface SettingsPanelProps {
  settings: AppSettings;
  onSave: (settings: AppSettings) => Promise<void>;
  onDraftChange?: (settings: AppSettings) => void;
}

function colorInputValue(color: string | undefined): string {
  const value = (color ?? "#FFFFFF").trim();
  if (/^#[0-9A-Fa-f]{6}$/.test(value)) {
    return value;
  }
  return "#FFFFFF";
}

function opacityPercent(opacity: number | undefined): number {
  return Math.round((opacity ?? DEFAULT_COMMENT_OPACITY) * 100);
}

export function SettingsPanel({ settings, onSave, onDraftChange }: SettingsPanelProps) {
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [fonts, setFonts] = useState<string[]>(["MS Gothic"]);
  const [saveState, setSaveState] = useState<"idle" | "saving" | "saved">("idle");
  const savedTimerRef = useRef<number | null>(null);
  const dirtyRef = useRef(false);

  const updateDraft = useCallback(
    (next: AppSettings | ((prev: AppSettings) => AppSettings)) => {
      dirtyRef.current = true;
      setDraft((prev) => {
        const updated = typeof next === "function" ? next(prev) : next;
        onDraftChange?.(updated);
        return updated;
      });
    },
    [onDraftChange],
  );

  useEffect(() => {
    if (dirtyRef.current) {
      return;
    }
    setDraft(settings);
    onDraftChange?.(settings);
  }, [settings, onDraftChange]);

  useEffect(() => {
    return () => {
      if (savedTimerRef.current !== null) {
        window.clearTimeout(savedTimerRef.current);
      }
    };
  }, []);

  useEffect(() => {
    listSystemFonts()
      .then(setFonts)
      .catch(() => undefined);
  }, []);

  const fontOptions = useMemo(() => {
    const selected = draft.font_family ?? "MS Gothic";
    if (fonts.includes(selected)) {
      return fonts;
    }
    return [selected, ...fonts];
  }, [draft.font_family, fonts]);

  return (
    <div className="settings-panel" data-testid="settings-panel">
      <div className="settings-intro">
        <h2>設定</h2>
        <p>レンダリングとダウンロードの挙動を調整</p>
      </div>

      <div className="settings-grid">
        <label className="field">
          <span className="field-label">FFmpeg パス</span>
          <input
            data-testid="ffmpeg-path"
            value={draft.ffmpeg_path ?? ""}
            onChange={(e) => updateDraft({ ...draft, ffmpeg_path: e.target.value || null })}
            placeholder="デフォルトで同梱 FFmpeg を使用"
          />
        </label>

        <label className="field">
          <span className="field-label">OAuth トークン</span>
          <input
            data-testid="oauth-token"
            type="password"
            value={draft.oauth_token ?? ""}
            onChange={(e) => updateDraft({ ...draft, oauth_token: e.target.value || null })}
            placeholder="サブスク限定配信で利用"
            autoComplete="off"
          />
        </label>

        <label className="field">
          <span className="field-label">ダウンロードスレッド数</span>
          <input
            data-testid="download-threads"
            type="number"
            min={1}
            max={32}
            value={draft.download_threads}
            onChange={(e) =>
              updateDraft({ ...draft, download_threads: Number(e.target.value) || 4 })
            }
          />
        </label>

        <label className="field">
          <span className="field-label">フォント</span>
          <select
            data-testid="font-family"
            value={draft.font_family ?? "MS Gothic"}
            onChange={(e) => updateDraft({ ...draft, font_family: e.target.value || null })}
          >
            {fontOptions.map((font) => (
              <option key={font} value={font}>
                {font}
              </option>
            ))}
          </select>
        </label>

        <label className="field">
          <span className="field-label">フォントサイズ (px)</span>
          <input
            data-testid="font-size"
            type="number"
            min={8}
            max={96}
            value={draft.font_size_px ?? DEFAULT_FONT_SIZE_PX}
            onChange={(e) =>
              updateDraft({
                ...draft,
                font_size_px: Math.min(
                  96,
                  Math.max(8, Number(e.target.value) || DEFAULT_FONT_SIZE_PX),
                ),
              })
            }
          />
        </label>

        <label className="field">
          <span className="field-label">フォント色</span>
          <input
            data-testid="font-color"
            type="color"
            className="color-input"
            value={colorInputValue(draft.font_color)}
            onChange={(e) => updateDraft({ ...draft, font_color: e.target.value.toUpperCase() })}
          />
        </label>

        <label className="field">
          <span className="field-label">
            コメント不透明度 ({opacityPercent(draft.comment_opacity)}%)
          </span>
          <span className="field-hint">コメントの薄さを調整</span>
          <div className="range-wrap">
            <input
              data-testid="comment-opacity"
              type="range"
              className="opacity-range"
              min={0}
              max={100}
              step={1}
              value={opacityPercent(draft.comment_opacity)}
              style={
                {
                  "--range-percent": `${opacityPercent(draft.comment_opacity)}%`,
                } as React.CSSProperties
              }
              onChange={(e) =>
                updateDraft({
                  ...draft,
                  comment_opacity: Number(e.target.value) / 100,
                })
              }
            />
          </div>
        </label>

        <label className="field">
          <span className="field-label">コメント描画時間 (秒)</span>
          <span className="field-hint">画面右端から左端までの移動時間</span>
          <input
            data-testid="scroll-traverse-seconds"
            type="number"
            min={MIN_SCROLL_TRAVERSE_SECONDS}
            max={MAX_SCROLL_TRAVERSE_SECONDS}
            step={0.1}
            value={draft.scroll_traverse_seconds ?? DEFAULT_SCROLL_TRAVERSE_SECONDS}
            onChange={(e) => {
              const parsed = Number(e.target.value);
              const seconds = Number.isFinite(parsed)
                ? parsed
                : DEFAULT_SCROLL_TRAVERSE_SECONDS;
              updateDraft({
                ...draft,
                scroll_traverse_seconds: Math.min(
                  MAX_SCROLL_TRAVERSE_SECONDS,
                  Math.max(MIN_SCROLL_TRAVERSE_SECONDS, Math.round(seconds * 10) / 10),
                ),
              });
            }}
          />
        </label>

        <label className="field field-span">
          <span className="field-label">NG コメント</span>
          <span className="field-hint">
            カンマ区切り。指定文字列を含むコメントは描画しない（大文字小文字の区別なし）
          </span>
          <textarea
            data-testid="ng-words"
            rows={5}
            value={draft.ng_words ?? ""}
            onChange={(e) => updateDraft({ ...draft, ng_words: e.target.value })}
            placeholder="例: spam, 荒らし, http://"
          />
        </label>
      </div>

      <div className="settings-actions">
        <button
          type="button"
          className="btn btn-accent"
          data-testid="settings-save"
          disabled={saveState === "saving"}
          onClick={() => {
            void (async () => {
              setSaveState("saving");
              try {
                await onSave(draft);
                dirtyRef.current = false;
                setSaveState("saved");
                if (savedTimerRef.current !== null) {
                  window.clearTimeout(savedTimerRef.current);
                }
                savedTimerRef.current = window.setTimeout(() => {
                  setSaveState("idle");
                  savedTimerRef.current = null;
                }, 2000);
              } catch {
                setSaveState("idle");
              }
            })();
          }}
        >
          {saveState === "saved" ? "✓ 保存しました" : "保存"}
        </button>
      </div>
    </div>
  );
}
