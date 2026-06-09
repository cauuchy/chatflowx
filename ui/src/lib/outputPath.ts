export const DEFAULT_OUTPUT_FILENAME = "output.mp4";

/** 手入力パスをジョブ用の出力ファイルパスに正規化する。 */
export function resolveOutputPath(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) {
    return DEFAULT_OUTPUT_FILENAME;
  }

  if (trimmed.endsWith("/") || trimmed.endsWith("\\")) {
    return `${trimmed}${DEFAULT_OUTPUT_FILENAME}`;
  }

  const lastSegment = trimmed.split(/[/\\]/).pop() ?? "";
  if (!lastSegment.includes(".")) {
    const separator = trimmed.includes("\\") ? "\\" : "/";
    return `${trimmed}${separator}${DEFAULT_OUTPUT_FILENAME}`;
  }

  return trimmed;
}
