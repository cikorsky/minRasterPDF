import { useCallback, useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import {
  AlertTriangle,
  CheckCircle2,
  Clock,
  Eye,
  FilePlus2,
  FolderOpen,
  FolderPlus,
  Languages,
  Loader2,
  Play,
  RotateCcw,
  ShieldCheck,
  Square,
  Trash2,
  XCircle,
} from "lucide-react";
import {
  GITHUB_REPO_URL,
  buildDefaultOutputPath,
  cancelCompression,
  computeSavingsPct,
  formatBytes,
  getDoctorStatus,
  inspectPdfs,
  isTauriRuntime,
  openGitHubRepo,
  parseIpcError,
  startBatchCompress,
  subscribeDragDrop,
  subscribeProgress,
  type DoctorStatus,
  type MaskCodecType,
  type ModeType,
  type PresetType,
} from "./ipc/client";
import { DICT, type Lang } from "./i18n";
import { SplitCompareModal } from "./components/SplitCompareModal";
import logoMark from "./assets/logo-mark.png";

type TaskStatus = "queued" | "running" | "done" | "cancelled" | "error";

interface QueueItem {
  id: string;
  inputPath: string;
  fileName: string;
  origBytes: number;
  pageCount: number;
  bookmarkCount: number;
  recommendedMode: string;
  status: TaskStatus;
  completedPages: number;
  totalPages: number;
  outputPath: string | null;
  outputBytes: number | null;
  errorMsg: string | null;
}

export function App() {
  const [lang, setLang] = useState<Lang>("zh");
  const t = DICT[lang];
  const inTauri = isTauriRuntime();

  const [doctor, setDoctor] = useState<DoctorStatus | null>(null);
  const [queue, setQueue] = useState<QueueItem[]>([]);
  const [isRunning, setIsRunning] = useState(false);
  const [isDragOver, setIsDragOver] = useState(false);
  const [bannerErr, setBannerErr] = useState<string | null>(null);

  // Module 1: Top horizontal compression parameters
  const [mode, setMode] = useState<ModeType>("auto");
  const [preset, setPreset] = useState<PresetType>("balanced");
  const [maskCodec, setMaskCodec] = useState<MaskCodecType>("auto");
  const [keepBookmarks, setKeepBookmarks] = useState(true);
  const [useWatermark, setUseWatermark] = useState(false);
  const [watermarkText, setWatermarkText] = useState("内部资料 禁止复制");

  // Module 3: Output directory
  const [outputDir, setOutputDir] = useState<string | null>(null);

  // 1:1 Split Compare Modal
  const [compareTarget, setCompareTarget] = useState<{
    origPath: string;
    compPath: string;
    fileName: string;
  } | null>(null);

  // Floating tooltip for long filenames (fixed position prevents table overflow clipping)
  const [hoveredTip, setHoveredTip] = useState<{
    fileName: string;
    inputPath: string;
    left: number;
    top: number;
    placeAbove: boolean;
  } | null>(null);

  const showFileTooltip = useCallback(
    (el: HTMLElement, fileName: string, inputPath: string) => {
      const rect = el.getBoundingClientRect();
      const placeAbove = rect.bottom + 96 > window.innerHeight;
      setHoveredTip({
        fileName,
        inputPath,
        left: Math.max(12, Math.min(rect.left, window.innerWidth - 360)),
        top: placeAbove ? rect.top - 8 : rect.bottom + 8,
        placeAbove,
      });
    },
    [],
  );

  const importPaths = useCallback(
    async (paths: string[]) => {
      if (!inTauri || paths.length === 0) return;
      setBannerErr(null);
      try {
        const inspected = await inspectPdfs(paths);
        setQueue((prev) => {
          const existing = new Set(prev.map((p) => p.inputPath));
          const added: QueueItem[] = [];
          for (const item of inspected) {
            if (existing.has(item.path)) continue;
            added.push({
              id: `${Date.now()}_${Math.random().toString(36).slice(2, 8)}`,
              inputPath: item.path,
              fileName: item.file_name,
              origBytes: item.size_bytes,
              pageCount: item.page_count,
              bookmarkCount: item.bookmark_count,
              recommendedMode: item.recommended_mode,
              status: "queued",
              completedPages: 0,
              totalPages: item.page_count,
              outputPath: null,
              outputBytes: null,
              errorMsg: null,
            });
          }
          return [...prev, ...added];
        });
      } catch (e) {
        const p = parseIpcError(e);
        setBannerErr(`${p.code}: ${p.message}`);
      }
    },
    [inTauri],
  );

  useEffect(() => {
    if (!inTauri) return;
    getDoctorStatus()
      .then(setDoctor)
      .catch((e) => {
        const p = parseIpcError(e);
        setBannerErr(`${p.code}: ${p.message}`);
      });

    let unlistenProgress: (() => void) | null = null;
    let unlistenDragDrop: (() => void) | null = null;

    subscribeProgress((ev) => {
      if (ev.kind === "batch_finished") {
        setIsRunning(false);
        return;
      }
      setQueue((prev) =>
        prev.map((item) => {
          if (item.id !== ev.task_id) return item;
          if (ev.kind === "progress") {
            return {
              ...item,
              status: "running",
              completedPages: ev.completed,
              totalPages: ev.total || item.pageCount,
            };
          }
          if (ev.kind === "done") {
            return {
              ...item,
              status: "done",
              completedPages: ev.completed,
              totalPages: ev.total,
              outputPath: ev.output_path,
              outputBytes: ev.output_bytes,
              errorMsg: null,
            };
          }
          if (ev.kind === "cancelled") {
            return { ...item, status: "cancelled" };
          }
          if (ev.kind === "error") {
            return {
              ...item,
              status: "error",
              errorMsg: ev.error ? `${ev.error.code}: ${ev.error.message}` : "Failed",
            };
          }
          return item;
        }),
      );
    })
      .then((fn) => {
        unlistenProgress = fn;
      })
      .catch(() => {});

    subscribeDragDrop((ev) => {
      if (ev.type === "enter" || ev.type === "over") {
        setIsDragOver(true);
      } else if (ev.type === "leave") {
        setIsDragOver(false);
      } else if (ev.type === "drop") {
        setIsDragOver(false);
        if (ev.paths && ev.paths.length > 0) {
          void importPaths(ev.paths);
        }
      }
    })
      .then((fn) => {
        unlistenDragDrop = fn;
      })
      .catch(() => {});

    return () => {
      if (unlistenProgress) unlistenProgress();
      if (unlistenDragDrop) unlistenDragDrop();
    };
  }, [inTauri, importPaths]);

  const handleAddFiles = useCallback(async () => {
    if (!inTauri || isRunning) return;
    try {
      const selected = await open({
        multiple: true,
        filters: [{ name: "PDF", extensions: ["pdf", "PDF"] }],
      });
      if (!selected) return;
      const paths = Array.isArray(selected) ? selected : [selected];
      await importPaths(paths);
    } catch (e) {
      const p = parseIpcError(e);
      setBannerErr(`${p.code}: ${p.message}`);
    }
  }, [inTauri, isRunning, importPaths]);

  const handleAddFolder = useCallback(async () => {
    if (!inTauri || isRunning) return;
    try {
      const selected = await open({ directory: true, multiple: true });
      if (!selected) return;
      const paths = Array.isArray(selected) ? selected : [selected];
      await importPaths(paths);
    } catch (e) {
      const p = parseIpcError(e);
      setBannerErr(`${p.code}: ${p.message}`);
    }
  }, [inTauri, isRunning, importPaths]);

  const handleChooseOutDir = useCallback(async () => {
    if (!inTauri || isRunning) return;
    try {
      const dir = await open({ directory: true, multiple: false });
      if (typeof dir === "string" && dir.length > 0) {
        setOutputDir(dir);
      }
    } catch (e) {
      const p = parseIpcError(e);
      setBannerErr(`${p.code}: ${p.message}`);
    }
  }, [inTauri, isRunning]);

  const handleStart = useCallback(async () => {
    if (!inTauri || queue.length === 0 || isRunning) return;
    const targets = queue.filter((q) => q.status !== "done");
    if (targets.length === 0) return;

    setBannerErr(null);
    setIsRunning(true);
    setQueue((prev) =>
      prev.map((item) =>
        item.status !== "done"
          ? { ...item, status: "queued", completedPages: 0, errorMsg: null }
          : item,
      ),
    );

    try {
      await startBatchCompress({
        tasks: targets.map((item) => ({
          id: item.id,
          input_path: item.inputPath,
          output_path: buildDefaultOutputPath(item.inputPath, outputDir),
        })),
        output_dir: outputDir,
        mode,
        preset,
        mask_codec: maskCodec,
        keep_bookmarks: keepBookmarks,
        watermark: useWatermark ? watermarkText : null,
      });
    } catch (e) {
      setIsRunning(false);
      const p = parseIpcError(e);
      setBannerErr(`${p.code}: ${p.message}`);
    }
  }, [
    inTauri,
    queue,
    isRunning,
    outputDir,
    mode,
    preset,
    maskCodec,
    keepBookmarks,
    useWatermark,
    watermarkText,
  ]);

  const handleCancel = useCallback(async () => {
    if (!inTauri) return;
    await cancelCompression();
  }, [inTauri]);

  const doneCount = queue.filter((q) => q.status === "done").length;
  const pendingCount = queue.filter((q) => q.status !== "done").length;

  const renderStatusBadge = (item: QueueItem) => {
    switch (item.status) {
      case "queued":
        return (
          <span className="badge badge-info">
            <Clock size={12} />
            {t.statusQueued}
          </span>
        );
      case "running": {
        const pct =
          item.totalPages > 0 ? Math.round((item.completedPages / item.totalPages) * 100) : 0;
        return (
          <div>
            <span className="badge badge-info tabular-nums">
              <Loader2 size={12} className="spin" />
              {t.statusRunning} ({item.completedPages}/{item.totalPages})
            </span>
            <div className="progress-track">
              <div className="progress-fill" style={{ width: `${pct}%` }} />
            </div>
          </div>
        );
      }
      case "done":
        return (
          <span className="badge badge-ok">
            <CheckCircle2 size={12} />
            {t.statusDone}
          </span>
        );
      case "cancelled":
        return (
          <span className="badge badge-warn">
            <AlertTriangle size={12} />
            {t.statusCancelled}
          </span>
        );
      case "error":
        return (
          <div>
            <span className="badge badge-err">
              <XCircle size={12} />
              {t.statusError}
            </span>
            {item.errorMsg && (
              <div className="file-meta" style={{ maxWidth: 220, wordBreak: "break-word" }}>
                {item.errorMsg}
              </div>
            )}
          </div>
        );
    }
  };

  return (
    <div className="app-shell">
      {/* Level 1: Title & Global Engine Status */}
      <header className="topbar">
        <div className="brand-group">
          <img src={logoMark} alt={t.appName} className="brand-logo" />
          <h1 className="brand-title">{t.appName}</h1>
          <span className="brand-sub">{t.tagline}</span>
        </div>
        <div className="topbar-actions">
          {doctor ? (
            <span className={`badge ${doctor.pdfium_ready ? "badge-ok" : "badge-err"}`}>
              <ShieldCheck size={14} />
              {doctor.pdfium_ready
                ? `${t.engineReady} · ${doctor.cpu_threads}T`
                : t.engineMissing}
            </span>
          ) : (
            <span className="badge badge-neutral">v0.2.1</span>
          )}
          <button
            type="button"
            className="btn btn-sm btn-github"
            title={`${t.githubTooltip} (${GITHUB_REPO_URL})`}
            aria-label={t.githubBtn}
            onClick={() => {
              openGitHubRepo().catch((e) => {
                const p = parseIpcError(e);
                setBannerErr(`${p.code}: ${p.message}`);
              });
            }}
          >
            <svg viewBox="0 0 24 24" width="15" height="15" fill="currentColor" aria-hidden="true">
              <path d="M12 0.297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12" />
            </svg>
            <span>GitHub</span>
          </button>
          <button
            type="button"
            className="btn btn-sm"
            onClick={() => setLang((l) => (l === "zh" ? "en" : "zh"))}
          >
            <Languages size={14} />
            {lang === "zh" ? "EN" : "中文"}
          </button>
        </div>
      </header>

      {!inTauri && (
        <div className="banner-notice">
          <AlertTriangle size={16} />
          <span>{t.desktopHint}</span>
        </div>
      )}

      {bannerErr && (
        <div className="banner-error" role="alert">
          <span>{bannerErr}</span>
          <button type="button" className="btn btn-sm" onClick={() => setBannerErr(null)}>
            {t.modalClose}
          </button>
        </div>
      )}

      <main className="workspace-flow">
        {/* Level 2 · Module 1: Horizontal Compression Parameters */}
        <section className="module-card" aria-label={t.stepSettings}>
          <div className="module-header">
            <h2 className="module-title">{t.stepSettings}</h2>
          </div>
          <div className="params-grid">
            <div className="params-row">
              <div className="param-group">
                <span className="param-label">{t.labelMode}</span>
                <div className="segmented" role="group" aria-label={t.labelMode}>
                  {(
                    [
                      ["auto", t.modeAuto],
                      ["doc-mrc", t.modeDocMrc],
                      ["ppt-adaptive", t.modePpt],
                    ] as const
                  ).map(([val, label]) => (
                    <button
                      key={val}
                      type="button"
                      className={`segmented-btn ${mode === val ? "active" : ""}`}
                      disabled={isRunning}
                      onClick={() => setMode(val)}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>

              <div className="param-group">
                <span className="param-label">{t.labelPreset}</span>
                <div className="segmented" role="group" aria-label={t.labelPreset}>
                  {(
                    [
                      ["screen", t.presetScreen],
                      ["balanced", t.presetBalanced],
                      ["print", t.presetPrint],
                    ] as const
                  ).map(([val, label]) => (
                    <button
                      key={val}
                      type="button"
                      className={`segmented-btn ${preset === val ? "active" : ""}`}
                      disabled={isRunning}
                      onClick={() => setPreset(val)}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>

              {mode !== "ppt-adaptive" && (
                <div className="param-group">
                  <label className="param-label" htmlFor="select-mask">
                    {t.labelMask}
                  </label>
                  <select
                    id="select-mask"
                    className="inline-select"
                    value={maskCodec}
                    disabled={isRunning}
                    onChange={(e) => setMaskCodec(e.target.value as MaskCodecType)}
                  >
                    <option value="auto">{t.maskAuto}</option>
                    <option value="ccitt4">{t.maskCcitt4}</option>
                    <option value="flate">{t.maskFlate}</option>
                    <option value="jbig2" disabled={doctor ? !doctor.jbig2_available : false}>
                      {t.maskJbig2}
                    </option>
                  </select>
                </div>
              )}
            </div>

            <div className="params-row">
              <label className="checkbox-pill">
                <input
                  type="checkbox"
                  checked={keepBookmarks}
                  disabled={isRunning}
                  onChange={(e) => setKeepBookmarks(e.target.checked)}
                />
                <span>{t.labelBookmarks}</span>
              </label>

              <label className="checkbox-pill">
                <input
                  type="checkbox"
                  checked={useWatermark}
                  disabled={isRunning}
                  onChange={(e) => setUseWatermark(e.target.checked)}
                />
                <span>{t.labelWatermark}</span>
              </label>

              {useWatermark && (
                <div className="param-group" style={{ flex: 1 }}>
                  <label className="param-label" htmlFor="input-wm">
                    {t.labelWatermarkText}
                  </label>
                  <input
                    id="input-wm"
                    type="text"
                    className="inline-input"
                    value={watermarkText}
                    placeholder={t.watermarkPlaceholder}
                    disabled={isRunning}
                    onChange={(e) => setWatermarkText(e.target.value)}
                  />
                </div>
              )}
            </div>
          </div>
        </section>

        {/* Level 2 · Module 2: Import Dropzone & Full-Width Queue Table */}
        <section className="module-card" aria-label={t.stepQueue}>
          <div className="module-header">
            <h2 className="module-title">{t.stepQueue}</h2>
            <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
              {queue.length > 0 && (
                <span className="module-summary tabular-nums">
                  {t.queueSummary
                    .replace("{total}", String(queue.length))
                    .replace("{done}", String(doneCount))
                    .replace("{pending}", String(pendingCount))}
                </span>
              )}
              <button
                type="button"
                className="btn btn-sm"
                disabled={isRunning || doneCount === 0}
                onClick={() => setQueue((prev) => prev.filter((q) => q.status !== "done"))}
              >
                {t.clearDone}
              </button>
            </div>
          </div>

          <div className="import-area">
            <div className={`dropzone ${isDragOver ? "drag-active" : ""}`}>
              <div className="dropzone-info">
                <div className="dropzone-icon">
                  <FilePlus2 size={20} />
                </div>
                <div>
                  <div className="dropzone-title">
                    {isDragOver ? t.dropActive : t.dropTitle}
                  </div>
                  <div className="dropzone-sub">{t.dropSub}</div>
                </div>
              </div>
              <div className="dropzone-actions">
                <button
                  type="button"
                  className="btn"
                  disabled={!inTauri || isRunning}
                  onClick={handleAddFiles}
                >
                  <FilePlus2 size={15} />
                  {t.addFiles}
                </button>
                <button
                  type="button"
                  className="btn"
                  disabled={!inTauri || isRunning}
                  onClick={handleAddFolder}
                >
                  <FolderPlus size={15} />
                  {t.addFolder}
                </button>
              </div>
            </div>
          </div>

          {queue.length === 0 ? (
            <div style={{ padding: "44px 16px", textAlign: "center", color: "#5f6368" }}>
              <div style={{ fontWeight: 600, marginBottom: 4 }}>{t.emptyTitle}</div>
              <div style={{ fontSize: 12.5 }}>{t.emptyDesc}</div>
            </div>
          ) : (
            <div className="queue-table-wrap">
              <table className="queue-table">
                <thead>
                  <tr>
                    <th>{t.colFile}</th>
                    <th>{t.colRoute}</th>
                    <th className="num">{t.colSourceSize}</th>
                    <th className="num">{t.colOutputSize}</th>
                    <th className="num">{t.colRatio}</th>
                    <th>{t.colStatus}</th>
                    <th>{t.colActions}</th>
                  </tr>
                </thead>
                <tbody>
                  {queue.map((item) => {
                    const hasOut = item.outputBytes !== null;
                    const ratioStr = hasOut
                      ? computeSavingsPct(item.origBytes, item.outputBytes!)
                      : "—";
                    const isSmaller =
                      hasOut && item.outputBytes! <= item.origBytes;

                    return (
                      <tr key={item.id}>
                        <td className="file-cell">
                          <div
                            className="file-name-wrap"
                            tabIndex={0}
                            title={`${item.fileName}\n${item.inputPath}`}
                            onMouseEnter={(e) =>
                              showFileTooltip(e.currentTarget, item.fileName, item.inputPath)
                            }
                            onMouseLeave={() => setHoveredTip(null)}
                            onFocus={(e) =>
                              showFileTooltip(e.currentTarget, item.fileName, item.inputPath)
                            }
                            onBlur={() => setHoveredTip(null)}
                          >
                            <span className="file-name">{item.fileName}</span>
                          </div>
                          <div className="file-meta tabular-nums">
                            {item.pageCount} {t.pagesUnit} · {item.bookmarkCount} {t.bookmarksUnit}
                          </div>
                        </td>

                        <td>
                          <span className="badge badge-neutral">
                            {item.recommendedMode === "ppt-adaptive"
                              ? t.routePpt
                              : t.routeMrc}
                          </span>
                        </td>

                        <td className="num">{formatBytes(item.origBytes)}</td>

                        <td className="num">
                          {hasOut ? formatBytes(item.outputBytes!) : "—"}
                        </td>

                        <td className="num">
                          {hasOut ? (
                            <span className={isSmaller ? "ratio-save" : "ratio-grow"}>
                              {ratioStr}
                            </span>
                          ) : (
                            "—"
                          )}
                        </td>

                        <td>{renderStatusBadge(item)}</td>

                        <td>
                          <div className="row-actions">
                            <button
                              type="button"
                              className="btn btn-sm"
                              title={t.openSrcDirBtn}
                              disabled={!inTauri}
                              onClick={() => revealItemInDir(item.inputPath)}
                            >
                              <FolderOpen size={13} />
                              {t.sourceDirShort}
                            </button>

                            {item.status === "done" && item.outputPath && (
                              <>
                                <button
                                  type="button"
                                  className="btn btn-sm"
                                  onClick={() =>
                                    setCompareTarget({
                                      origPath: item.inputPath,
                                      compPath: item.outputPath!,
                                      fileName: item.fileName,
                                    })
                                  }
                                >
                                  <Eye size={13} />
                                  {t.compareBtn}
                                </button>
                                <button
                                  type="button"
                                  className="btn btn-sm"
                                  title={t.openOutDirBtn}
                                  onClick={() => {
                                    if (item.outputPath) revealItemInDir(item.outputPath);
                                  }}
                                >
                                  <FolderOpen size={13} />
                                  {t.outDirShort}
                                </button>
                              </>
                            )}

                            {(item.status === "done" ||
                              item.status === "error" ||
                              item.status === "cancelled") && (
                              <button
                                type="button"
                                className="btn btn-sm"
                                title={t.recompressBtn}
                                disabled={isRunning}
                                onClick={() =>
                                  setQueue((prev) =>
                                    prev.map((q) =>
                                      q.id === item.id
                                        ? {
                                            ...q,
                                            status: "queued",
                                            completedPages: 0,
                                            errorMsg: null,
                                          }
                                        : q,
                                    ),
                                  )
                                }
                              >
                                <RotateCcw size={13} />
                              </button>
                            )}

                            <button
                              type="button"
                              className="btn btn-sm"
                              disabled={isRunning}
                              title={t.removeBtn}
                              aria-label={t.removeBtn}
                              onClick={() =>
                                setQueue((prev) => prev.filter((q) => q.id !== item.id))
                              }
                            >
                              <Trash2 size={13} />
                            </button>
                          </div>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </section>
      </main>

      {/* Level 2 · Module 3: Sticky Bottom Output & Run Footer */}
      <footer className="bottom-bar" aria-label={t.stepExecute}>
        <div className="bottom-bar-inner">
          <div className="output-group">
            <span className="param-label">{t.stepExecute}</span>
            <span className="param-label" style={{ opacity: 0.55 }}>
              ·
            </span>
            <span className="param-label">{t.labelOutDir}:</span>
            <span
              className="output-path-pill"
              title={outputDir ?? t.outDirSame}
            >
              {outputDir ?? t.outDirSame}
            </span>
            <button
              type="button"
              className="btn btn-sm"
              disabled={!inTauri || isRunning}
              onClick={handleChooseOutDir}
            >
              <FolderOpen size={13} />
              {t.chooseDir}
            </button>
            {outputDir && (
              <button
                type="button"
                className="btn btn-sm"
                disabled={isRunning}
                onClick={() => setOutputDir(null)}
              >
                {t.resetDir}
              </button>
            )}
            <span className="safety-note">
              <ShieldCheck size={14} color="#137333" />
              {t.overwriteWarn}
            </span>
          </div>

          <div className="execute-group">
            {!isRunning ? (
              <button
                type="button"
                className="btn btn-primary"
                disabled={!inTauri || pendingCount === 0}
                onClick={handleStart}
              >
                <Play size={15} />
                {t.startBtn}
              </button>
            ) : (
              <button type="button" className="btn btn-danger" onClick={handleCancel}>
                <Square size={15} />
                {t.cancelBtn}
              </button>
            )}
          </div>
        </div>
      </footer>

      {hoveredTip && (
        <div
          className="file-tooltip"
          role="tooltip"
          style={{
            left: hoveredTip.left,
            top: hoveredTip.top,
            transform: hoveredTip.placeAbove ? "translateY(-100%)" : undefined,
          }}
        >
          <div style={{ fontWeight: 600, marginBottom: 2 }}>{hoveredTip.fileName}</div>
          <div style={{ opacity: 0.82 }}>
            {t.sourcePathPrefix}
            {hoveredTip.inputPath}
          </div>
        </div>
      )}

      {compareTarget && (
        <SplitCompareModal
          lang={lang}
          origPath={compareTarget.origPath}
          compPath={compareTarget.compPath}
          fileName={compareTarget.fileName}
          onClose={() => setCompareTarget(null)}
        />
      )}
    </div>
  );
}
