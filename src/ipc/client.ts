import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview, type DragDropEvent } from "@tauri-apps/api/webview";
import { openUrl } from "@tauri-apps/plugin-opener";

export const GITHUB_REPO_URL = "https://github.com/cikorsky/minRasterPDF";

export type ModeType = "auto" | "doc-mrc" | "ppt-adaptive";
export type PresetType = "screen" | "balanced" | "print";
export type MaskCodecType = "auto" | "ccitt4" | "flate" | "jbig2";

export interface IpcError {
  code: string;
  message: string;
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
  suggested_output: string;
}

export interface BatchTaskInput {
  id: string;
  input_path: string;
  output_path: string | null;
}

export interface BatchCompressRequest {
  tasks: BatchTaskInput[];
  output_dir: string | null;
  mode: ModeType;
  preset: PresetType;
  mask_codec: MaskCodecType;
  keep_bookmarks: boolean;
  watermark: string | null;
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
  bookmarks_preserved: number | null;
  elapsed_sec: number | null;
  error: IpcError | null;
}

export interface ComparePreviewResponse {
  page_1based: number;
  total_pages: number;
  width: number;
  height: number;
  ssim2: number;
  orig_data_url: string;
  comp_data_url: string;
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

export function buildDefaultOutputPath(inputPath: string, outputDir: string | null): string {
  const slash = Math.max(inputPath.lastIndexOf("/"), inputPath.lastIndexOf("\\"));
  const fileName = slash >= 0 ? inputPath.slice(slash + 1) : inputPath;
  const stem = fileName.toLowerCase().endsWith(".pdf") ? fileName.slice(0, -4) : fileName;
  const outName = `${stem}_minraster.pdf`;
  if (outputDir && outputDir.trim().length > 0) {
    const cleanDir = outputDir.replace(/[\\/]+$/, "");
    const sep = cleanDir.includes("\\") ? "\\" : "/";
    return `${cleanDir}${sep}${outName}`;
  }
  const dir = slash >= 0 ? inputPath.slice(0, slash) : ".";
  const sep = inputPath.includes("\\") ? "\\" : "/";
  return `${dir}${sep}${outName}`;
}

export async function getDoctorStatus(): Promise<DoctorStatus> {
  return invoke<DoctorStatus>("doctor_status");
}

export async function inspectPdfs(paths: string[]): Promise<PdfInspectItem[]> {
  return invoke<PdfInspectItem[]>("inspect_pdfs", { paths });
}

export async function startBatchCompress(req: BatchCompressRequest): Promise<void> {
  return invoke<void>("start_batch_compress", { req });
}

export async function cancelCompression(): Promise<void> {
  return invoke<void>("cancel_compression");
}

export async function renderComparePair(
  origPath: string,
  compPath: string,
  pageNumber: number,
): Promise<ComparePreviewResponse> {
  return invoke<ComparePreviewResponse>("render_compare_pair", {
    origPath,
    compPath,
    pageNumber,
  });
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
