import { useCallback, useEffect, useRef, useState } from "react";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { JobView } from "./components/JobView";
import { SettingsPanel } from "./components/SettingsPanel";
import { resolveTrimRequest, type TrimState } from "./lib/time";
import {
  cancelJob,
  fetchVodPreview,
  getSettings,
  listenJobCancelled,
  listenJobDone,
  listenJobFailed,
  listenJobProgress,
  listenOauthTokenPrompt,
  notifyVideoComplete,
  openOutputFile,
  openOutputFolder,
  pickOutputPath,
  resolveOutputPath,
  respondOauthPrompt,
  saveSettings,
  startJob,
  validateTrim,
  type AppSettings,
  type ProgressEvent,
  type VodPreview,
} from "./lib/tauri";
import appIcon from "../src-tauri/icons/icon.png";
import "./App.css";

type AppView = "create" | "settings";

function App() {
  const [view, setView] = useState<AppView>("create");
  const [vodInput, setVodInput] = useState("");
  const [preview, setPreview] = useState<VodPreview | null>(null);
  const [outputPath, setOutputPath] = useState("output.mp4");
  const [previewBusy, setPreviewBusy] = useState(false);
  const [jobRunning, setJobRunning] = useState(false);
  const [error, setError] = useState("");
  const [jobId, setJobId] = useState<string | null>(null);
  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const [completedPath, setCompletedPath] = useState<string | null>(null);
  const [oauthPromptJobId, setOauthPromptJobId] = useState<string | null>(null);
  const [settings, setSettings] = useState<AppSettings>({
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
  const settingsDraftRef = useRef<AppSettings>(settings);
  const [trim, setTrim] = useState<TrimState>({
    beginningEnabled: false,
    beginningText: "00:00:00",
    endingEnabled: false,
    endingText: "00:00:00",
  });

  useEffect(() => {
    getSettings()
      .then((loaded) => {
        setSettings(loaded);
        settingsDraftRef.current = loaded;
      })
      .catch(() => undefined);
  }, []);

  const handleSettingsDraftChange = useCallback((draft: AppSettings) => {
    settingsDraftRef.current = draft;
  }, []);

  useEffect(() => {
    let unlistenProgress: (() => void) | undefined;
    let unlistenDone: (() => void) | undefined;
    let unlistenFailed: (() => void) | undefined;
    let unlistenCancelled: (() => void) | undefined;
    let unlistenOauthPrompt: (() => void) | undefined;

    void Promise.all([
      listenJobProgress((event) => {
        setProgress(event);
      }).then((fn) => {
        unlistenProgress = fn;
      }),
      listenJobDone((event) => {
        setJobRunning(false);
        setJobId(null);
        setProgress(null);
        setCompletedPath(event.output_path);
        setView("create");
        void notifyVideoComplete(event.output_path).catch(() => undefined);
      }).then((fn) => {
        unlistenDone = fn;
      }),
      listenJobFailed((event) => {
        setJobRunning(false);
        setJobId(null);
        setProgress(null);
        setOauthPromptJobId(null);
        setError(event.error);
        setView("create");
      }).then((fn) => {
        unlistenFailed = fn;
      }),
      listenJobCancelled(() => {
        setJobRunning(false);
        setJobId(null);
        setProgress(null);
        setOauthPromptJobId(null);
        setView("create");
      }).then((fn) => {
        unlistenCancelled = fn;
      }),
      listenOauthTokenPrompt((event) => {
        setOauthPromptJobId(event.job_id);
      }).then((fn) => {
        unlistenOauthPrompt = fn;
      }),
    ]);

    return () => {
      unlistenProgress?.();
      unlistenDone?.();
      unlistenFailed?.();
      unlistenCancelled?.();
      unlistenOauthPrompt?.();
    };
  }, []);

  async function handleFetchPreview() {
    setError("");
    setCompletedPath(null);
    setPreviewBusy(true);
    try {
      const result = await fetchVodPreview(vodInput);
      setPreview(result);
    } catch (e) {
      setPreview(null);
      setError(String(e));
    } finally {
      setPreviewBusy(false);
    }
  }

  async function handleStartJob() {
    if (!preview) return;
    setError("");
    setCompletedPath(null);
    setProgress(null);

    const resolved = resolveTrimRequest(trim, preview.length_seconds);
    if (resolved.error) {
      setError(resolved.error);
      return;
    }

    try {
      await validateTrim({
        trim_beginning: resolved.trim_beginning ?? null,
        trim_ending: resolved.trim_ending ?? null,
        vod_length_seconds: preview.length_seconds ?? null,
      });
    } catch (e) {
      setError(String(e));
      return;
    }

    const resolvedOutputPath = resolveOutputPath(outputPath);

    setJobRunning(true);
    setView("create");
    try {
      const id = await startJob({
        vod_input: vodInput,
        output_path: resolvedOutputPath,
        vod_length_seconds: preview.length_seconds ?? null,
        trim_beginning: resolved.trim_beginning ?? null,
        trim_ending: resolved.trim_ending ?? null,
      });
      setJobId(id);
    } catch (e) {
      setJobRunning(false);
      setError(String(e));
    }
  }

  async function handleCancelJob() {
    if (!jobId) return;
    try {
      await cancelJob(jobId);
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleOauthPromptResponse(proceed: boolean) {
    if (!oauthPromptJobId) return;
    const currentJobId = oauthPromptJobId;
    setOauthPromptJobId(null);
    try {
      await respondOauthPrompt(currentJobId, proceed);
    } catch (e) {
      setError(String(e));
      setJobRunning(false);
      setJobId(null);
    }
  }

  async function handlePickOutputPath() {
    try {
      const picked = await pickOutputPath(outputPath);
      if (picked) {
        setOutputPath(picked);
      }
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleSaveSettings(next: AppSettings) {
    await saveSettings(next);
    setSettings(next);
    settingsDraftRef.current = next;
    setError("");
  }

  async function handleSetView(next: AppView) {
    if (view === "settings" && next === "create") {
      try {
        await handleSaveSettings(settingsDraftRef.current);
      } catch (e) {
        setError(String(e));
        return;
      }
    }
    setView(next);
  }

  return (
    <div className="shell">
      <header className="topbar">
        <div className="brand">
          <img src={appIcon} alt="" className="brand-icon" aria-hidden="true" />
          <div>
            <h1>ChatFlowX</h1>
            <p className="brand-tag">Twitch 弾幕オーバーレイ</p>
          </div>
        </div>
        <nav className="view-nav" aria-label="画面切り替え">
          <button
            type="button"
            className={`nav-tab${view === "create" ? " active" : ""}`}
            data-testid="nav-create"
            onClick={() => void handleSetView("create")}
          >
            作成
          </button>
          <button
            type="button"
            className={`nav-tab${view === "settings" ? " active" : ""}`}
            data-testid="open-settings"
            onClick={() => void handleSetView("settings")}
          >
            設定
          </button>
        </nav>
      </header>

      <main className="main">
        {view === "create" ? (
          <JobView
            vodInput={vodInput}
            preview={preview}
            outputPath={outputPath}
            trim={trim}
            previewBusy={previewBusy}
            jobRunning={jobRunning}
            progress={progress}
            completedPath={completedPath}
            error={error}
            onVodInputChange={setVodInput}
            onOutputPathChange={setOutputPath}
            onPickOutputPath={() => void handlePickOutputPath()}
            onTrimChange={setTrim}
            onFetchPreview={() => void handleFetchPreview()}
            onStartJob={() => void handleStartJob()}
            onCancelJob={() => void handleCancelJob()}
            onOpenFolder={() => {
              if (!completedPath) return;
              void openOutputFolder(completedPath).catch((e) => setError(String(e)));
            }}
            onPlayOutput={() => {
              if (!completedPath) return;
              void openOutputFile(completedPath).catch((e) => setError(String(e)));
            }}
          />
        ) : (
          <SettingsPanel
            settings={settings}
            onSave={handleSaveSettings}
            onDraftChange={handleSettingsDraftChange}
          />
        )}
      </main>

      <ConfirmDialog
        open={oauthPromptJobId !== null}
        title="OAuth トークン"
        message="無効なOAuthトークンです。トークンなしで続行しますか？"
        onConfirm={() => void handleOauthPromptResponse(true)}
        onCancel={() => void handleOauthPromptResponse(false)}
      />
    </div>
  );
}

export default App;
