import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import {
  AlertTriangle,
  CheckCircle2,
  Clock,
  Download,
  ExternalLink,
  Eye,
  FilePlus2,
  FolderOpen,
  FolderPlus,
  KeyRound,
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
  DEFAULT_SETTINGS,
  GITHUB_REPO_URL,
  buildCsvReport,
  buildDefaultOutputPath,
  cancelCompression,
  computeSavingsPct,
  formatBytes,
  getDoctorStatus,
  inspectPdfs,
  isTauriRuntime,
  loadSettings,
  openGitHubRepo,
  openOutputFile,
  parseIpcError,
  saveReportFile,
  saveSettings,
  startBatchCompress,
  subscribeDragDrop,
  subscribeProgress,
  type DoctorStatus,
  type MaskCodecType,
  type ModeType,
  type PersistedSettings,
  type PresetType,
  type WatermarkDensityType,
  type WatermarkModeType,
  type WatermarkStrengthType,
} from "./ipc/client";
import { DICT } from "./i18n";
import { SplitCompareModal } from "./components/SplitCompareModal";
import { WatermarkPreview } from "./components/WatermarkPreview";
import logoMark from "./assets/logo-mark.png";

type TaskStatus =
  | "queued"
  | "running"
  | "done"
  | "cancelled"
  | "error"
  | "needs_password";

interface QueueItem {
  id: string;
  inputPath: string;
  fileName: string;
  origBytes: number;
  pageCount: number;
  bookmarkCount: number;
  recommendedMode: string;
  modeOverride: ModeType | null;
  isVectorSource: boolean;
  relativeSubpath: string | null;
  password: string | null;
  status: TaskStatus;
  completedPages: number;
  totalPages: number;
  outputPath: string | null;
  outputBytes: number | null;
  avgKbPerPage: number | null;
  fontObjectsCount: number | null;
  extractedTextChars: number | null;
  elapsedSec: number | null;
  errorMsg: string | null;
}

function formatDuration(sec: number): string {
  if (!Number.isFinite(sec) || sec <= 0) return "0s";
  const s = Math.ceil(sec);
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${m}m ${rem}s`;
}

export function App() {
  const [initial] = useState<PersistedSettings>(() => loadSettings());

  const [lang, setLang] = useState<"zh" | "en">(initial.lang);
  const t = DICT[lang];
  const inTauri = isTauriRuntime();

  const [doctor, setDoctor] = useState<DoctorStatus | null>(null);
  const [queue, setQueue] = useState<QueueItem[]>([]);
  const [isRunning, setIsRunning] = useState(false);
  const [isDragOver, setIsDragOver] = useState(false);
  const [bannerErr, setBannerErr] = useState<string | null>(null);
  const [bannerOk, setBannerOk] = useState<string | null>(null);

  // Module 1: Parameters (auto-persisted to localStorage)
  const [mode, setMode] = useState<ModeType>(initial.mode);
  const [preset, setPreset] = useState<PresetType>(initial.preset);
  const [maskCodec, setMaskCodec] = useState<MaskCodecType>(initial.maskCodec);
  const [keepBookmarks, setKeepBookmarks] = useState(initial.keepBookmarks);
  const [useWatermark, setUseWatermark] = useState(initial.useWatermark);
  const [watermarkText, setWatermarkText] = useState(initial.watermarkText);
  const [watermarkMode, setWatermarkMode] = useState<WatermarkModeType>(
    initial.watermarkMode,
  );
  const [watermarkStrength, setWatermarkStrength] =
    useState<WatermarkStrengthType>(initial.watermarkStrength);
  const [watermarkDensity, setWatermarkDensity] =
    useState<WatermarkDensityType>(initial.watermarkDensity);

  // Module 3: Output & execution
  const [outputDir, setOutputDir] = useState<string | null>(initial.outputDir);
  const [outputSuffix, setOutputSuffix] = useState(initial.outputSuffix);
  const [preserveDirTree, setPreserveDirTree] = useState(initial.preserveDirTree);

  const batchStartRef = useRef<number | null>(null);
  const [etaText, setEtaText] = useState<string | null>(null);

  // Compare modal
  const [compareTarget, setCompareTarget] = useState<{
    origPath: string;
    compPath: string;
    fileName: string;
  } | null>(null);

  // Password prompt modal
  const [pwdTarget, setPwdTarget] = useState<QueueItem | null>(null);
  const [pwdValue, setPwdValue] = useState("");

  // Hover tooltip for long filenames
  const [hoveredTip, setHoveredTip] = useState<{
    fileName: string;
    inputPath: string;
    left: number;
    top: number;
    placeAbove: boolean;
  } | null>(null);

  useEffect(() => {
    saveSettings({
      lang,
      mode,
      preset,
      maskCodec,
      keepBookmarks,
      useWatermark,
      watermarkText,
      watermarkMode,
      watermarkStrength,
      watermarkDensity,
      outputDir,
      outputSuffix,
      preserveDirTree,
    });
  }, [
    lang,
    mode,
    preset,
    maskCodec,
    keepBookmarks,
    useWatermark,
    watermarkText,
    watermarkMode,
    watermarkStrength,
    watermarkDensity,
    outputDir,
    outputSuffix,
    preserveDirTree,
  ]);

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

  const handleResetDefaults = useCallback(() => {
    setMode(DEFAULT_SETTINGS.mode);
    setPreset(DEFAULT_SETTINGS.preset);
    setMaskCodec(DEFAULT_SETTINGS.maskCodec);
    setKeepBookmarks(DEFAULT_SETTINGS.keepBookmarks);
    setUseWatermark(DEFAULT_SETTINGS.useWatermark);
    setWatermarkText(DEFAULT_SETTINGS.watermarkText);
    setWatermarkMode(DEFAULT_SETTINGS.watermarkMode);
    setWatermarkStrength(DEFAULT_SETTINGS.watermarkStrength);
    setWatermarkDensity(DEFAULT_SETTINGS.watermarkDensity);
    setOutputDir(DEFAULT_SETTINGS.outputDir);
    setOutputSuffix(DEFAULT_SETTINGS.outputSuffix);
    setPreserveDirTree(DEFAULT_SETTINGS.preserveDirTree);
  }, []);

  const importPaths = useCallback(
    async (paths: string[], passwords?: Record<string, string>) => {
      if (!inTauri || paths.length === 0) return;
      setBannerErr(null);
      setBannerOk(null);
      try {
        const inspected = await inspectPdfs(paths, passwords);
        setQueue((prev) => {
          const byPath = new Map(prev.map((p) => [p.inputPath, p]));
          for (const item of inspected) {
            const existing = byPath.get(item.path);
            const itemStatus: TaskStatus = item.needs_password
              ? "needs_password"
              : item.error
                ? "error"
                : "queued";
            const enteredPwd = passwords?.[item.path] ?? existing?.password ?? null;

            if (existing) {
              // Refresh locked/failed items once unlocked
              if (existing.status === "needs_password" || passwords?.[item.path]) {
                byPath.set(item.path, {
                  ...existing,
                  pageCount: item.page_count,
                  bookmarkCount: item.bookmark_count,
                  recommendedMode: item.recommended_mode,
                  isVectorSource: item.is_vector_source,
                  password: enteredPwd,
                  status: itemStatus,
                  totalPages: item.page_count,
                  errorMsg: item.error ? `${item.error.code}: ${item.error.message}` : null,
                });
              }
              continue;
            }

            byPath.set(item.path, {
              id: `${Date.now()}_${Math.random().toString(36).slice(2, 8)}`,
              inputPath: item.path,
              fileName: item.file_name,
              origBytes: item.size_bytes,
              pageCount: item.page_count,
              bookmarkCount: item.bookmark_count,
              recommendedMode: item.recommended_mode,
              modeOverride: null,
              isVectorSource: item.is_vector_source,
              relativeSubpath: item.relative_subpath,
              password: enteredPwd,
              status: itemStatus,
              completedPages: 0,
              totalPages: item.page_count,
              outputPath: null,
              outputBytes: null,
              avgKbPerPage: null,
              fontObjectsCount: null,
              extractedTextChars: null,
              elapsedSec: null,
              errorMsg: item.error ? `${item.error.code}: ${item.error.message}` : null,
            });
          }
          return Array.from(byPath.values());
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
        batchStartRef.current = null;
        setEtaText(null);
        return;
      }
      setQueue((prev) => {
        const next = prev.map((item) => {
          if (item.id !== ev.task_id) return item;
          if (ev.kind === "progress") {
            return {
              ...item,
              status: "running" as const,
              completedPages: ev.completed,
              totalPages: ev.total || item.pageCount,
            };
          }
          if (ev.kind === "done") {
            return {
              ...item,
              status: "done" as const,
              completedPages: ev.completed,
              totalPages: ev.total,
              outputPath: ev.output_path,
              outputBytes: ev.output_bytes,
              avgKbPerPage: ev.avg_kb_per_page,
              isVectorSource: ev.is_vector_source ?? item.isVectorSource,
              fontObjectsCount: ev.font_objects_count,
              extractedTextChars: ev.extracted_text_chars,
              elapsedSec: ev.elapsed_sec,
              errorMsg: null,
            };
          }
          if (ev.kind === "cancelled") {
            return { ...item, status: "cancelled" as const };
          }
          if (ev.kind === "error") {
            const isPwd = ev.error?.code === "PASSWORD_REQUIRED";
            return {
              ...item,
              status: (isPwd ? "needs_password" : "error") as TaskStatus,
              errorMsg: ev.error ? `${ev.error.code}: ${ev.error.message}` : "Failed",
            };
          }
          return item;
        });

        // Estimate remaining batch ETA from active pages
        if (batchStartRef.current !== null && ev.kind === "progress") {
          const activeItems = next.filter(
            (q) => q.status === "running" || q.status === "queued" || q.status === "done",
          );
          const totalPagesAll = activeItems.reduce((a, b) => a + (b.totalPages || 0), 0);
          const donePagesAll = activeItems.reduce(
            (a, b) => a + (b.status === "done" ? b.totalPages : b.completedPages),
            0,
          );
          const elapsed = (Date.now() - batchStartRef.current) / 1000;
          if (donePagesAll >= 2 && totalPagesAll > donePagesAll && elapsed > 0.5) {
            const rate = donePagesAll / elapsed;
            const rem = (totalPagesAll - donePagesAll) / rate;
            setEtaText(formatDuration(rem));
          }
        }
        return next;
      });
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

  const handleUnlockSubmit = useCallback(async () => {
    if (!pwdTarget || !pwdValue) return;
    const targetPath = pwdTarget.inputPath;
    const pwd = pwdValue;
    setPwdTarget(null);
    setPwdValue("");
    await importPaths([targetPath], { [targetPath]: pwd });
  }, [pwdTarget, pwdValue, importPaths]);

  const handleStart = useCallback(async () => {
    if (!inTauri || queue.length === 0 || isRunning) return;
    const targets = queue.filter(
      (q) => q.status === "queued" || q.status === "cancelled" || q.status === "error",
    );
    if (targets.length === 0) return;

    setBannerErr(null);
    setBannerOk(null);
    setIsRunning(true);
    batchStartRef.current = Date.now();
    setEtaText(null);

    const targetIds = new Set(targets.map((x) => x.id));
    setQueue((prev) =>
      prev.map((item) =>
        targetIds.has(item.id)
          ? { ...item, status: "queued", completedPages: 0, errorMsg: null }
          : item,
      ),
    );

    try {
      await startBatchCompress({
        tasks: targets.map((item) => ({
          id: item.id,
          input_path: item.inputPath,
          output_path: buildDefaultOutputPath(
            item.inputPath,
            outputDir,
            outputSuffix,
            item.relativeSubpath,
            preserveDirTree,
          ),
          mode_override: item.modeOverride,
          password: item.password,
          relative_subpath: item.relativeSubpath,
        })),
        output_dir: outputDir,
        mode,
        preset,
        mask_codec: maskCodec,
        keep_bookmarks: keepBookmarks,
        watermark: useWatermark ? watermarkText : null,
        watermark_mode: watermarkMode,
        watermark_strength: watermarkStrength,
        watermark_density: watermarkDensity,
        output_suffix: outputSuffix,
        preserve_dir_tree: preserveDirTree,
      });
    } catch (e) {
      setIsRunning(false);
      batchStartRef.current = null;
      const p = parseIpcError(e);
      setBannerErr(`${p.code}: ${p.message}`);
    }
  }, [
    inTauri,
    queue,
    isRunning,
    outputDir,
    outputSuffix,
    preserveDirTree,
    mode,
    preset,
    maskCodec,
    keepBookmarks,
    useWatermark,
    watermarkText,
    watermarkMode,
    watermarkStrength,
    watermarkDensity,
  ]);

  const handleCancel = useCallback(async () => {
    if (!inTauri) return;
    await cancelCompression();
  }, [inTauri]);

  const handleRetryFailed = useCallback(() => {
    if (isRunning) return;
    setQueue((prev) =>
      prev.map((q) =>
        q.status === "error" || q.status === "cancelled"
          ? { ...q, status: "queued", completedPages: 0, errorMsg: null }
          : q,
      ),
    );
  }, [isRunning]);

  const handleExportReport = useCallback(async () => {
    if (!inTauri || queue.length === 0) return;
    setBannerErr(null);
    setBannerOk(null);
    try {
      const savePath = await save({
        defaultPath: `minrasterpdf_report_${new Date().toISOString().slice(0, 10)}.csv`,
        filters: [
          { name: "CSV Report", extensions: ["csv"] },
          { name: "JSON Report", extensions: ["json"] },
        ],
      });
      if (!savePath) return;

      const rows = queue.map((item) => ({
        fileName: item.fileName,
        inputPath: item.inputPath,
        outputPath: item.outputPath,
        sourceType: item.isVectorSource ? ("vector" as const) : ("raster" as const),
        route: item.modeOverride ?? item.recommendedMode,
        origBytes: item.origBytes,
        outputBytes: item.outputBytes,
        avgKbPerPage: item.avgKbPerPage,
        pages: item.pageCount,
        bookmarks: item.bookmarkCount,
        fontObjects: item.fontObjectsCount,
        extractedTextChars: item.extractedTextChars,
        status: item.status,
        elapsedSec: item.elapsedSec,
      }));
      const content = savePath.toLowerCase().endsWith(".json")
        ? JSON.stringify(rows, null, 2)
        : buildCsvReport(rows);
      await saveReportFile(savePath, content);
      setBannerOk(t.reportSaved.replace("{path}", savePath));
    } catch (e) {
      const p = parseIpcError(e);
      setBannerErr(`${p.code}: ${p.message}`);
    }
  }, [inTauri, queue, t.reportSaved]);

  const doneCount = queue.filter((q) => q.status === "done").length;
  const failedCount = queue.filter(
    (q) => q.status === "error" || q.status === "cancelled",
  ).length;
  const pendingCount = queue.filter(
    (q) => q.status === "queued" || q.status === "cancelled" || q.status === "error",
  ).length;

  const batchTotals = useMemo(() => {
    const completedItems = queue.filter((q) => q.status === "done" && q.outputBytes !== null);
    if (completedItems.length === 0) return null;
    const inBytes = completedItems.reduce((a, b) => a + b.origBytes, 0);
    const outBytes = completedItems.reduce((a, b) => a + (b.outputBytes ?? 0), 0);
    return {
      inBytes,
      outBytes,
      ratio: computeSavingsPct(inBytes, outBytes),
    };
  }, [queue]);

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
      case "needs_password":
        return (
          <button
            type="button"
            className="btn btn-sm"
            disabled={isRunning}
            onClick={() => {
              setPwdTarget(item);
              setPwdValue("");
            }}
          >
            <KeyRound size={12} color="#b06000" />
            {t.unlockBtn}
          </button>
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
            <span className="badge badge-neutral">v0.4.0</span>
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

      {bannerOk && (
        <div
          className="banner-notice"
          style={{ background: "#e6f4ea", borderColor: "#b7e1cd", color: "#137333" }}
        >
          <CheckCircle2 size={16} />
          <span style={{ flex: 1 }}>{bannerOk}</span>
          <button type="button" className="btn btn-sm" onClick={() => setBannerOk(null)}>
            {t.modalClose}
          </button>
        </div>
      )}

      <main className="workspace-flow">
        {/* Level 2 · Module 1: Horizontal Compression Parameters */}
        <section className="module-card" aria-label={t.stepSettings}>
          <div className="module-header">
            <h2 className="module-title">{t.stepSettings}</h2>
            <button
              type="button"
              className="btn btn-sm"
              disabled={isRunning}
              onClick={handleResetDefaults}
            >
              <RotateCcw size={12} />
              {t.resetDefaults}
            </button>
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

            {useWatermark && (
              <div className="wm-config-bar">
                <div className="wm-controls-col">
                  <div className="params-row">
                    <div className="param-group">
                      <label className="param-label" htmlFor="select-wm-mode">
                        {t.labelWmMode}
                      </label>
                      <select
                        id="select-wm-mode"
                        className="inline-select"
                        value={watermarkMode}
                        disabled={isRunning}
                        onChange={(e) => setWatermarkMode(e.target.value as WatermarkModeType)}
                      >
                        <option value="overlay">{t.wmModeOverlay}</option>
                        <option value="burn-in">{t.wmModeBurnIn}</option>
                      </select>
                    </div>
                  </div>
                  <div className="params-row">
                    <div className="param-group">
                      <span className="param-label">{t.labelWmStrength}</span>
                      <div className="segmented" role="group" aria-label={t.labelWmStrength}>
                        {(
                          [
                            ["light", t.wmStrengthLight],
                            ["medium", t.wmStrengthMedium],
                            ["strong", t.wmStrengthStrong],
                          ] as const
                        ).map(([val, label]) => (
                          <button
                            key={val}
                            type="button"
                            className={`segmented-btn ${watermarkStrength === val ? "active" : ""}`}
                            disabled={isRunning}
                            onClick={() => setWatermarkStrength(val)}
                          >
                            {label}
                          </button>
                        ))}
                      </div>
                    </div>

                    <div className="param-group">
                      <span className="param-label">{t.labelWmDensity}</span>
                      <div className="segmented" role="group" aria-label={t.labelWmDensity}>
                        {(
                          [
                            ["sparse", t.wmDensitySparse],
                            ["normal", t.wmDensityNormal],
                            ["dense", t.wmDensityDense],
                          ] as const
                        ).map(([val, label]) => (
                          <button
                            key={val}
                            type="button"
                            className={`segmented-btn ${watermarkDensity === val ? "active" : ""}`}
                            disabled={isRunning}
                            onClick={() => setWatermarkDensity(val)}
                          >
                            {label}
                          </button>
                        ))}
                      </div>
                    </div>
                  </div>
                </div>
                <WatermarkPreview
                  text={watermarkText}
                  strength={watermarkStrength}
                  density={watermarkDensity}
                  caption={t.wmPreviewCaption}
                />
              </div>
            )}
          </div>
        </section>

        {/* Level 2 · Module 2: Import Dropzone & Full-Width Queue Table */}
        <section className="module-card" aria-label={t.stepQueue}>
          <div className="module-header">
            <h2 className="module-title">{t.stepQueue}</h2>
            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
              {queue.length > 0 && (
                <span className="module-summary tabular-nums">
                  {t.queueSummary
                    .replace("{total}", String(queue.length))
                    .replace("{done}", String(doneCount))
                    .replace("{pending}", String(pendingCount))}
                </span>
              )}
              {batchTotals && (
                <span className="badge badge-ok tabular-nums">
                  {t.batchTotals
                    .replace("{inSize}", formatBytes(batchTotals.inBytes))
                    .replace("{outSize}", formatBytes(batchTotals.outBytes))
                    .replace("{ratio}", batchTotals.ratio)}
                </span>
              )}
              {etaText && isRunning && (
                <span className="badge badge-info tabular-nums">
                  {t.etaLabel.replace("{eta}", etaText)}
                </span>
              )}
              {failedCount > 0 && (
                <button
                  type="button"
                  className="btn btn-sm"
                  disabled={isRunning}
                  onClick={handleRetryFailed}
                >
                  <RotateCcw size={12} />
                  {t.retryFailed}
                </button>
              )}
              <button
                type="button"
                className="btn btn-sm"
                disabled={!inTauri || queue.length === 0}
                onClick={handleExportReport}
              >
                <Download size={12} />
                {t.exportReport}
              </button>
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
                    const isSmaller = hasOut && item.outputBytes! <= item.origBytes;
                    const kbPageStr =
                      item.avgKbPerPage !== null ? item.avgKbPerPage.toFixed(1) : "—";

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
                            <span
                              className={`source-tag ${item.isVectorSource ? "vector" : ""}`}
                            >
                              {item.isVectorSource ? t.sourceVectorTag : t.sourceRasterTag}
                            </span>
                          </div>
                        </td>

                        <td>
                          <select
                            className="route-select-inline"
                            aria-label={t.colRoute}
                            disabled={isRunning || item.status === "running"}
                            value={item.modeOverride ?? "global"}
                            onChange={(e) => {
                              const val = e.target.value;
                              setQueue((prev) =>
                                prev.map((q) =>
                                  q.id === item.id
                                    ? {
                                        ...q,
                                        modeOverride:
                                          val === "global" ? null : (val as ModeType),
                                      }
                                    : q,
                                ),
                              );
                            }}
                          >
                            <option value="global">
                              {t.routeFollowGlobal} (
                              {item.recommendedMode === "ppt-adaptive"
                                ? t.routePpt
                                : t.routeMrc}
                              )
                            </option>
                            <option value="doc-mrc">{t.routeMrc}</option>
                            <option value="ppt-adaptive">{t.routePpt}</option>
                          </select>
                        </td>

                        <td className="num">{formatBytes(item.origBytes)}</td>

                        <td className="num">
                          {hasOut ? formatBytes(item.outputBytes!) : "—"}
                        </td>

                        <td className="num">
                          {hasOut ? (
                            <span
                              className={isSmaller ? "ratio-save" : "ratio-grow"}
                              title={
                                !isSmaller && item.isVectorSource
                                  ? t.vectorGrowHint.replace("{kb}", kbPageStr)
                                  : undefined
                              }
                            >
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
                                  title={t.openFileBtn}
                                  onClick={() => {
                                    if (item.outputPath) {
                                      openOutputFile(item.outputPath).catch((e) => {
                                        const p = parseIpcError(e);
                                        setBannerErr(`${p.code}: ${p.message}`);
                                      });
                                    }
                                  }}
                                >
                                  <ExternalLink size={13} />
                                  {t.openFileBtn}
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
                              onClick={() => {
                                setHoveredTip(null);
                                setQueue((prev) => prev.filter((q) => q.id !== item.id));
                              }}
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
            <span className="output-path-pill" title={outputDir ?? t.outDirSame}>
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
              <>
                <button
                  type="button"
                  className="btn btn-sm"
                  disabled={isRunning}
                  onClick={() => setOutputDir(null)}
                >
                  {t.resetDir}
                </button>
                <label className="checkbox-pill" style={{ padding: "3px 8px", fontSize: 12 }}>
                  <input
                    type="checkbox"
                    checked={preserveDirTree}
                    disabled={isRunning}
                    onChange={(e) => setPreserveDirTree(e.target.checked)}
                  />
                  <span>{t.labelPreserveTree}</span>
                </label>
              </>
            )}

            <label className="param-group" style={{ gap: 6 }}>
              <span className="param-label">{t.labelSuffix}:</span>
              <input
                type="text"
                className="suffix-input"
                value={outputSuffix}
                disabled={isRunning}
                onChange={(e) => setOutputSuffix(e.target.value)}
              />
            </label>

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

      {pwdTarget && (
        <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label={t.passwordModalTitle}>
          <div className="pwd-modal">
            <strong>{t.passwordModalTitle}</strong>
            <div className="file-meta" style={{ wordBreak: "break-all" }}>
              {pwdTarget.fileName}
            </div>
            <div className="file-meta">{t.passwordModalDesc}</div>
            <input
              type="password"
              autoFocus
              className="inline-input"
              style={{ maxWidth: "none", width: "100%" }}
              placeholder={t.passwordPlaceholder}
              value={pwdValue}
              onChange={(e) => setPwdValue(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void handleUnlockSubmit();
                if (e.key === "Escape") setPwdTarget(null);
              }}
            />
            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
              <button type="button" className="btn btn-sm" onClick={() => setPwdTarget(null)}>
                {t.passwordCancel}
              </button>
              <button
                type="button"
                className="btn btn-primary"
                style={{ padding: "5px 14px", fontSize: 13 }}
                disabled={!pwdValue}
                onClick={() => void handleUnlockSubmit()}
              >
                {t.passwordConfirm}
              </button>
            </div>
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
