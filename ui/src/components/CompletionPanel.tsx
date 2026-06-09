export interface CompletionPanelProps {
  outputPath: string;
  onOpenFolder: () => void;
  onPlay: () => void;
}

export function CompletionPanel({ outputPath, onOpenFolder, onPlay }: CompletionPanelProps) {
  return (
    <section className="completion-block" data-testid="completion-panel">
      <div className="completion-text">
        <span className="completion-badge">完了</span>
        <span className="mono output-path" data-testid="output-path">
          {outputPath}
        </span>
      </div>
      <div className="completion-actions">
        <button type="button" className="btn btn-accent" data-testid="play-output" onClick={onPlay}>
          再生
        </button>
        <button type="button" className="btn btn-ghost" data-testid="open-folder" onClick={onOpenFolder}>
          フォルダ
        </button>
      </div>
    </section>
  );
}
