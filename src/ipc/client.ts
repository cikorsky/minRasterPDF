import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview, type DragDropEvent } from "@tauri-apps/api/webview";
import { openUrl } from "@tauri-apps/plugin-opener";

export const GITHUB_REPO_URL = "https://github.com/cikorsky/minRasterPDF";
export const SETTINGS_STORAGE_KEY = "minrasterpdf.workbench.settings.v1";

export type ModeType = "auto" | "doc-mrc" | "ppt-adaptive";
export type PresetType = "screen" | "balanced" | "print";
export type MaskCodecType = "auto" | "ccitt4" | "flate" | "jbig2";
export type WatermarkModeType = "overlay" | "burn-in";
export type WatermarkStrengthType = "light" | "medium" | "strong";
export type WatermarkDensityType = "sparse" | "normal" | "dense";

export interface IpcError {
  code: string;
  message: string;
}

export interface TocItem {
  level: number;
  title: string;
  page_index: number;
}

export interface DoctorStatus {
  pdfium_ready: boolean;
  pdfium_path: string | null;
  cpu_threads: number;
  version: string;
  jbig2_available: boolean;
}

export interface PdfInspectItem {
  path: string;
  file_name: string;
  size_bytes: number;
  page_count: number;
  bookmark_count: number;
  recommended_mode: string;
  is_vector_source: boolean;
  suggested_output: string;
  relative_subpath: string | null;
  needs_password: boolean;
  error: IpcError | null;
}

export interface BatchTaskInput {
  id: string;
  input_path: string;
  output_path: string | null;
  mode_override: ModeType | null;
  password: string | null;
  relative_subpath: string | null;
}

export interface BatchCompressRequest {
  tasks: BatchTaskInput[];
  output_dir: string | null;
  mode: ModeType;
  preset: PresetType;
  mask_codec: MaskCodecType;
  keep_bookmarks: boolean;
  watermark: string | null;
  watermark_mode: WatermarkModeType;
  watermark_strength: WatermarkStrengthType;
  watermark_density: WatermarkDensityType;
  output_suffix: string | null;
  preserve_dir_tree: boolean;
}

export interface BatchEventPayload {
  task_id: string;
  kind: "progress" | "done" | "error" | "cancelled" | "batch_finished";
  completed: number;
  total: number;
  route: string | null;
  output_path: string | null;
  output_bytes: number | null;
  orig_bytes: number | null;
  avg_kb_per_page: number | null;
  is_vector_source: boolean | null;
  font_objects_count: number | null;
  extracted_text_chars: number | null;
  bookmarks_preserved: number | null;
  elapsed_sec: number | null;
  error: IpcError | null;
}

export interface CompareMeta {
  page_1based: number;
  total_pages: number;
  width: number;
  height: number;
  ssim2: number;
  font_objects_count: number;
  extracted_text_chars: number;
  bookmarks: TocItem[];
}

export interface ComparePreviewBinary {
  meta: CompareMeta;
  origBlob: Blob;
  compBlob: Blob;
}

export interface PersistedSettings {
  lang: "zh" | "en";
  mode: ModeType;
  preset: PresetType;
  maskCodec: MaskCodecType;
  keepBookmarks: boolean;
  useWatermark: boolean;
  watermarkText: string;
  watermarkMode: WatermarkModeType;
  watermarkStrength: WatermarkStrengthType;
  watermarkDensity: WatermarkDensityType;
  outputDir: string | null;
  outputSuffix: string;
  preserveDirTree: boolean;
}

export const DEFAULT_SETTINGS: PersistedSettings = {
  lang: "zh",
  mode: "auto",
  preset: "balanced",
  maskCodec: "auto",
  keepBookmarks: true,
  useWatermark: false,
  watermarkText: "内部资料 禁止复制",
  watermarkMode: "overlay",
  watermarkStrength: "light",
  watermarkDensity: "normal",
  outputDir: null,
  outputSuffix: "_minraster",
  preserveDirTree: false,
};

export function loadSettings(): PersistedSettings {
  try {
    if (typeof localStorage === "undefined") return { ...DEFAULT_SETTINGS };
    const raw = localStorage.getItem(SETTINGS_STORAGE_KEY);
    if (!raw) return { ...DEFAULT_SETTINGS };
    const parsed = JSON.parse(raw) as Partial<PersistedSettings>;
    return {
      ...DEFAULT_SETTINGS,
      ...parsed,
      outputSuffix:
        typeof parsed.outputSuffix === "string" && parsed.outputSuffix.trim().length > 0
          ? parsed.outputSuffix
          : DEFAULT_SETTINGS.outputSuffix,
    };
  } catch {
    return { ...DEFAULT_SETTINGS };
  }
}

export function saveSettings(s: PersistedSettings): void {
  try {
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(SETTINGS_STORAGE_KEY, JSON.stringify(s));
    }
  } catch {
    // Ignore quota or restricted storage errors
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function parseIpcError(err: unknown): IpcError {
  if (err && typeof err === "object" && "code" in err && "message" in err) {
    return {
      code: String((err as Record<string, unknown>).code),
      message: String((err as Record<string, unknown>).message),
    };
  }
  if (err instanceof Error) {
    return { code: "CLIENT_ERROR", message: err.message };
  }
  return { code: "UNKNOWN_ERROR", message: String(err) };
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let val = bytes;
  let u = 0;
  while (val >= 1024 && u < units.length - 1) {
    val /= 1024;
    u += 1;
  }
  return `${val >= 10 || u === 0 ? val.toFixed(1) : val.toFixed(2)} ${units[u]}`;
}

export function computeSavingsPct(origBytes: number, outBytes: number): string {
  if (origBytes <= 0) return "0%";
  const pct = ((origBytes - outBytes) / origBytes) * 100;
  if (pct >= 0) {
    return `-${pct.toFixed(1)}%`;
  }
  return `+${Math.abs(pct).toFixed(1)}%`;
}

export function sanitizeSuffix(suffix: string | null | undefined): string {
  const cleaned = (suffix ?? "")
    .trim()
    .replace(/[/\\:*?"<>|]/g, "");
  return cleaned.length > 0 ? cleaned : "_minraster";
}

export function buildDefaultOutputPath(
  inputPath: string,
  outputDir: string | null,
  suffix = "_minraster",
  relativeSubpath?: string | null,
  preserveDirTree = false,
): string {
  const slash = Math.max(inputPath.lastIndexOf("/"), inputPath.lastIndexOf("\\"));
  const fileName = slash >= 0 ? inputPath.slice(slash + 1) : inputPath;
  const stem = fileName.toLowerCase().endsWith(".pdf") ? fileName.slice(0, -4) : fileName;
  const outName = `${stem}${sanitizeSuffix(suffix)}.pdf`;

  if (outputDir && outputDir.trim().length > 0) {
    const cleanDir = outputDir.replace(/[\\/]+$/, "");
    const sep = cleanDir.includes("\\") ? "\\" : "/";
    if (preserveDirTree && relativeSubpath) {
      const normalized = relativeSubpath.replace(/\\/g, "/");
      const lastSlash = normalized.lastIndexOf("/");
      if (lastSlash > 0) {
        const safeSegs = normalized
          .slice(0, lastSlash)
          .split("/")
          .filter((seg) => seg.length > 0 && seg !== "." && seg !== "..");
        if (safeSegs.length > 0) {
          return `${cleanDir}${sep}${safeSegs.join(sep)}${sep}${outName}`;
        }
      }
    }
    return `${cleanDir}${sep}${outName}`;
  }
  const dir = slash >= 0 ? inputPath.slice(0, slash) : ".";
  const sep = inputPath.includes("\\") ? "\\" : "/";
  return `${dir}${sep}${outName}`;
}

export function parseCompareBinaryFrame(raw: ArrayBuffer | Uint8Array): ComparePreviewBinary {
  const bytes = raw instanceof Uint8Array ? raw : new Uint8Array(raw);
  if (bytes.byteLength < 8) {
    throw new Error("Invalid compare preview binary frame");
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const metaLen = view.getUint32(0, true);
  const metaEnd = 4 + metaLen;
  if (metaEnd + 4 > bytes.byteLength) {
    throw new Error("Truncated compare preview metadata");
  }
  const metaJson = new TextDecoder().decode(bytes.subarray(4, metaEnd));
  const meta = JSON.parse(metaJson) as CompareMeta;

  const origLen = view.getUint32(metaEnd, true);
  const origStart = metaEnd + 4;
  const origEnd = origStart + origLen;
  if (origEnd > bytes.byteLength) {
    throw new Error("Truncated compare preview images");
  }
  const origBytes = bytes.slice(origStart, origEnd);
  const compBytes = bytes.slice(origEnd);

  return {
    meta,
    origBlob: new Blob([origBytes], { type: "image/png" }),
    compBlob: new Blob([compBytes], { type: "image/png" }),
  };
}

export interface ReportRow {
  fileName: string;
  inputPath: string;
  outputPath: string | null;
  sourceType: "vector" | "raster";
  route: string;
  origBytes: number;
  outputBytes: number | null;
  avgKbPerPage: number | null;
  pages: number;
  bookmarks: number;
  fontObjects: number | null;
  extractedTextChars: number | null;
  status: string;
  elapsedSec: number | null;
}

export function buildCsvReport(rows: ReportRow[]): string {
  const esc = (v: unknown) => {
    const s = v === null || v === undefined ? "" : String(v);
    return /[,"\n\r]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
  };
  const header = [
    "file_name",
    "source_type",
    "route",
    "pages",
    "bookmarks",
    "orig_bytes",
    "output_bytes",
    "ratio",
    "avg_kb_per_page",
    "font_objects",
    "extracted_text_chars",
    "status",
    "elapsed_sec",
    "input_path",
    "output_path",
  ].join(",");
  const lines = rows.map((r) =>
    [
      esc(r.fileName),
      esc(r.sourceType),
      esc(r.route),
      esc(r.pages),
      esc(r.bookmarks),
      esc(r.origBytes),
      esc(r.outputBytes ?? ""),
      esc(r.outputBytes !== null ? computeSavingsPct(r.origBytes, r.outputBytes) : ""),
      esc(r.avgKbPerPage !== null ? r.avgKbPerPage.toFixed(2) : ""),
      esc(r.fontObjects ?? ""),
      esc(r.extractedTextChars ?? ""),
      esc(r.status),
      esc(r.elapsedSec !== null ? r.elapsedSec.toFixed(2) : ""),
      esc(r.inputPath),
      esc(r.outputPath ?? ""),
    ].join(","),
  );
  return `\uFEFF${[header, ...lines].join("\n")}\n`;
}

export async function getDoctorStatus(): Promise<DoctorStatus> {
  return invoke<DoctorStatus>("doctor_status");
}

export async function inspectPdfs(
  paths: string[],
  passwords?: Record<string, string>,
): Promise<PdfInspectItem[]> {
  return invoke<PdfInspectItem[]>("inspect_pdfs", { paths, passwords });
}

export async function startBatchCompress(req: BatchCompressRequest): Promise<void> {
  return invoke<void>("start_batch_compress", { req });
}

export async function cancelCompression(): Promise<void> {
  return invoke<void>("cancel_compression");
}

export async function renderComparePairBinary(
  origPath: string,
  compPath: string,
  pageNumber: number,
): Promise<ComparePreviewBinary> {
  const raw = await invoke<ArrayBuffer>("render_compare_pair_bin", {
    origPath,
    compPath,
    pageNumber,
  });
  return parseCompareBinaryFrame(raw);
}

export async function openOutputFile(path: string): Promise<void> {
  return invoke<void>("open_output_file", { path });
}

export async function saveReportFile(path: string, content: string): Promise<void> {
  return invoke<void>("save_report_file", { path, content });
}

export async function subscribeProgress(
  handler: (payload: BatchEventPayload) => void,
): Promise<UnlistenFn> {
  return listen<BatchEventPayload>("compression-progress", (ev) => {
    handler(ev.payload);
  });
}

export async function subscribeDragDrop(
  handler: (payload: DragDropEvent) => void,
): Promise<UnlistenFn> {
  return getCurrentWebview().onDragDropEvent((ev) => {
    handler(ev.payload);
  });
}

export async function openGitHubRepo(): Promise<void> {
  if (isTauriRuntime()) {
    await openUrl(GITHUB_REPO_URL);
  } else if (typeof window !== "undefined") {
    window.open(GITHUB_REPO_URL, "_blank", "noopener,noreferrer");
  }
}
