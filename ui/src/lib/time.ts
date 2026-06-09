export interface TrimState {
  beginningEnabled: boolean;
  beginningText: string;
  endingEnabled: boolean;
  endingText: string;
}

export interface ResolvedTrim {
  trim_beginning?: number;
  trim_ending?: number;
  error?: string;
}

export function parseTimeInput(input: string): number | null {
  const trimmed = input.trim();
  if (!trimmed) return null;

  if (/^\d+(\.\d+)?$/.test(trimmed)) {
    const seconds = Number(trimmed);
    return Number.isFinite(seconds) && seconds >= 0 ? seconds : null;
  }

  const parts = trimmed.split(":").map((p) => p.trim());
  if (parts.length < 2 || parts.length > 3) return null;

  const nums = parts.map((p) => Number(p));
  if (nums.some((n) => !Number.isFinite(n) || n < 0)) return null;

  if (parts.length === 2) {
    const [mm, ss] = nums;
    if (ss >= 60) return null;
    return mm * 60 + ss;
  }

  const [hh, mm, ss] = nums;
  if (mm >= 60 || ss >= 60) return null;
  return hh * 3600 + mm * 60 + ss;
}

export function formatTime(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds));
  const hh = Math.floor(total / 3600);
  const mm = Math.floor((total % 3600) / 60);
  const ss = total % 60;
  return [hh, mm, ss].map((n) => String(n).padStart(2, "0")).join(":");
}

export function resolveTrimRequest(
  state: TrimState,
  vodLengthSeconds?: number | null,
): ResolvedTrim {
  const trim_beginning = state.beginningEnabled
    ? parseTimeInput(state.beginningText)
    : undefined;
  const trim_ending = state.endingEnabled ? parseTimeInput(state.endingText) : undefined;

  if (state.beginningEnabled && trim_beginning == null) {
    return { error: "開始位置の時刻形式が不正です（例: 00:01:00 または 90）" };
  }
  if (state.endingEnabled && trim_ending == null) {
    return { error: "終了位置の時刻形式が不正です（例: 00:03:00 または 180）" };
  }

  if (trim_beginning != null && trim_beginning < 0) {
    return { error: "開始位置は 0 以上にしてください" };
  }
  if (trim_ending != null && trim_ending <= 0) {
    return { error: "終了位置は 0 より大きくしてください" };
  }
  if (
    trim_beginning != null &&
    trim_ending != null &&
    trim_beginning >= trim_ending
  ) {
    return { error: "開始位置は終了位置より前である必要があります" };
  }
  if (
    trim_beginning != null &&
    trim_ending != null &&
    trim_ending - trim_beginning < 1
  ) {
    return { error: "トリム範囲は 1 秒以上にしてください" };
  }

  if (vodLengthSeconds != null) {
    if (trim_beginning != null && trim_beginning >= vodLengthSeconds) {
      return { error: "開始位置が動画の長さを超えています" };
    }
    if (trim_ending != null && trim_ending > vodLengthSeconds) {
      return { error: "終了位置が動画の長さを超えています" };
    }
  }

  return {
    trim_beginning: trim_beginning ?? undefined,
    trim_ending: trim_ending ?? undefined,
  };
}
