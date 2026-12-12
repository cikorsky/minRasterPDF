import { useCallback, useEffect, useRef, useState } from "react";
import { AlertTriangle, ChevronLeft, ChevronRight, ShieldCheck, X } from "lucide-react";
import {
  parseIpcError,
  renderComparePairBinary,
  type CompareMeta,
} from "../ipc/client";
import { DICT, type Lang } from "../i18n";

interface SplitCompareModalProps {
  lang: Lang;
  origPath: string;
  compPath: string;
  fileName: string;
  onClose: () => void;
}

type ZoomMode = "fit" | "100" | "200";

export function SplitCompareModal({
  lang,
  origPath,
  compPath,
  fileName,
  onClose,
}: SplitCompareModalProps) {
  const t = DICT[lang];
  const [page, setPage] = useState(1);
  const [jumpInput, setJumpInput] = useState("1");
  const [splitPct, setSplitPct] = useState(50);
  const [zoom, setZoom] = useState<ZoomMode>("fit");
  const [loading, setLoading] = useState(true);
  const [errMsg, setErrMsg] = useState<string | null>(null);
  const [meta, setMeta] = useState<CompareMeta | null>(null);
  const [urls, setUrls] = useState<{ orig: string; comp: string } | null>(null);

  const stageRef = useRef<HTMLDivElement | null>(null);
  const draggingRef = useRef(false);
  const activeUrlsRef = useRef<{ orig: string; comp: string } | null>(null);

  useEffect(() => {
    setJumpInput(String(page));
  }, [page]);

  const totalPages = meta?.total_pages ?? 1;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement) {
        if (e.key === "Escape") onClose();
        return;
      }
      if (e.key === "Escape") {
        onClose();
      } else if (e.key === "ArrowLeft") {
        setPage((p) => Math.max(1, p - 1));
      } else if (e.key === "ArrowRight") {
        setPage((p) => Math.min(totalPages, p + 1));
      } else if (e.key === "+" || e.key === "=") {
        setZoom((z) => (z === "fit" ? "100" : "200"));
      } else if (e.key === "-") {
        setZoom((z) => (z === "200" ? "100" : "fit"));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose, totalPages]);

  useEffect(() => {
    let alive = true;
    setLoading(true);
    setErrMsg(null);

    renderComparePairBinary(origPath, compPath, page)
      .then((res) => {
        const origUrl = URL.createObjectURL(res.origBlob);
        const compUrl = URL.createObjectURL(res.compBlob);
        if (!alive) {
          URL.revokeObjectURL(origUrl);
          URL.revokeObjectURL(compUrl);
          return;
        }
        if (activeUrlsRef.current) {
          URL.revokeObjectURL(activeUrlsRef.current.orig);
          URL.revokeObjectURL(activeUrlsRef.current.comp);
        }
        activeUrlsRef.current = { orig: origUrl, comp: compUrl };
        setMeta(res.meta);
        setUrls({ orig: origUrl, comp: compUrl });
      })
      .catch((e) => {
        if (alive) {
          const parsed = parseIpcError(e);
          setErrMsg(`${parsed.code}: ${parsed.message}`);
        }
      })
      .finally(() => {
        if (alive) setLoading(false);
      });

    return () => {
      alive = false;
    };
  }, [origPath, compPath, page]);

  useEffect(() => {
    return () => {
      if (activeUrlsRef.current) {
        URL.revokeObjectURL(activeUrlsRef.current.orig);
        URL.revokeObjectURL(activeUrlsRef.current.comp);
        activeUrlsRef.current = null;
      }
    };
  }, []);

  const updateSplitFromClientX = useCallback((clientX: number) => {
    const el = stageRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0) return;
    const pct = Math.max(0, Math.min(100, ((clientX - rect.left) / rect.width) * 100));
    setSplitPct(Math.round(pct));
  }, []);

  useEffect(() => {
    const onMove = (e: MouseEvent) => {
      if (!draggingRef.current) return;
      updateSplitFromClientX(e.clientX);
    };
    const onUp = () => {
      draggingRef.current = false;
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    return () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
  }, [updateSplitFromClientX]);

  const commitPageJump = () => {
    const num = Number.parseInt(jumpInput, 10);
    if (!Number.isFinite(num)) {
      setJumpInput(String(page));
      return;
    }
    const clamped = Math.max(1, Math.min(totalPages, num));
    setPage(clamped);
    setJumpInput(String(clamped));
  };

  const zoomClass =
    zoom === "100" ? "zoom-100" : zoom === "200" ? "zoom-200" : "zoom-fit";

  const isCleanAntiCopy =
    meta !== null && meta.font_objects_count === 0 && meta.extracted_text_chars === 0;

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label={t.modalTitle}>
      <div className="modal-card">
        <div className="modal-header">
          <div style={{ minWidth: 0 }}>
            <strong>{t.modalTitle}</strong>
            <div className="file-meta" style={{ wordBreak: "break-all" }}>
              {fileName}
            </div>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 10, flexShrink: 0 }}>
            {meta && (
              <span className={`badge ${isCleanAntiCopy ? "badge-ok" : "badge-warn"} tabular-nums`}>
                {isCleanAntiCopy ? <ShieldCheck size={14} /> : <AlertTriangle size={14} />}
                {(isCleanAntiCopy ? t.modalAntiCopyOk : t.modalAntiCopyWarn)
                  .replace("{fonts}", String(meta.font_objects_count))
                  .replace("{chars}", String(meta.extracted_text_chars))}
              </span>
            )}
            <button type="button" className="btn btn-sm" onClick={onClose} aria-label={t.modalClose}>
              <X size={15} />
              {t.modalClose}
            </button>
          </div>
        </div>

        <div className="modal-toolbar">
          <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
            <button
              type="button"
              className="btn btn-sm"
              disabled={loading || page <= 1}
              onClick={() => setPage((p) => Math.max(1, p - 1))}
            >
              <ChevronLeft size={14} />
              {t.modalPrev}
            </button>
            <span style={{ fontSize: 12.5, color: "#5f6368" }}>{t.modalPage}</span>
            <input
              type="text"
              inputMode="numeric"
              aria-label={t.modalJumpPlaceholder}
              className="page-jump-input"
              value={jumpInput}
              disabled={loading}
              onChange={(e) => setJumpInput(e.target.value)}
              onBlur={commitPageJump}
              onKeyDown={(e) => {
                if (e.key === "Enter") commitPageJump();
              }}
            />
            <span className="tabular-nums" style={{ fontSize: 12.5, fontWeight: 600 }}>
              / {totalPages}
            </span>
            <button
              type="button"
              className="btn btn-sm"
              disabled={loading || page >= totalPages}
              onClick={() => setPage((p) => Math.min(totalPages, p + 1))}
            >
              {t.modalNext}
              <ChevronRight size={14} />
            </button>

            {meta && meta.bookmarks.length > 0 && (
              <select
                className="inline-select"
                aria-label={t.modalBookmarksJump}
                value=""
                onChange={(e) => {
                  const target = Number.parseInt(e.target.value, 10);
                  if (Number.isFinite(target) && target >= 1) {
                    setPage(Math.min(totalPages, target));
                  }
                }}
              >
                <option value="">{t.modalBookmarksJump}</option>
                {meta.bookmarks.slice(0, 120).map((bm, i) => (
                  <option key={`${bm.page_index}_${i}`} value={bm.page_index + 1}>
                    {"\u00A0".repeat(Math.max(0, bm.level - 1) * 2)}
                    {bm.title} (P.{bm.page_index + 1})
                  </option>
                ))}
              </select>
            )}
          </div>

          <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
            <div className="segmented" role="group" aria-label="Zoom">
              <button
                type="button"
                className={`segmented-btn ${zoom === "fit" ? "active" : ""}`}
                onClick={() => setZoom("fit")}
              >
                {t.modalZoomFit}
              </button>
              <button
                type="button"
                className={`segmented-btn ${zoom === "100" ? "active" : ""}`}
                onClick={() => setZoom("100")}
              >
                {t.modalZoom100}
              </button>
              <button
                type="button"
                className={`segmented-btn ${zoom === "200" ? "active" : ""}`}
                onClick={() => setZoom("200")}
              >
                {t.modalZoom200}
              </button>
            </div>

            {meta && (
              <span className="badge badge-info tabular-nums">
                SSIMULACRA2: {meta.ssim2.toFixed(2)} ({meta.width}×{meta.height})
              </span>
            )}

            <label
              className="tabular-nums"
              style={{ fontSize: 12, display: "flex", alignItems: "center", gap: 6 }}
            >
              {splitPct}%
              <input
                type="range"
                min={0}
                max={100}
                value={splitPct}
                onChange={(e) => setSplitPct(Number(e.target.value))}
              />
            </label>
          </div>
        </div>

        <div className="compare-viewport">
          {loading && <div style={{ color: "#e8eaed", alignSelf: "center" }}>{t.modalLoading}</div>}
          {!loading && errMsg && (
            <div className="badge badge-err" style={{ alignSelf: "center" }}>
              {errMsg}
            </div>
          )}
          {!loading && meta && urls && (
            <div
              ref={stageRef}
              className={`compare-stage ${zoomClass}`}
              style={
                zoom === "100"
                  ? { width: meta.width }
                  : zoom === "200"
                    ? { width: meta.width * 2 }
                    : undefined
              }
              onMouseDown={(e) => {
                draggingRef.current = true;
                updateSplitFromClientX(e.clientX);
              }}
            >
              <img src={urls.comp} alt={t.modalComp} draggable={false} />
              <div
                className="compare-overlay"
                style={{ clipPath: `inset(0 ${100 - splitPct}% 0 0)` }}
              >
                <img src={urls.orig} alt={t.modalOrig} draggable={false} />
              </div>
              <div className="compare-divider" style={{ left: `${splitPct}%` }} />
              <span className="compare-label" style={{ left: 10 }}>
                {t.modalOrig}
              </span>
              <span className="compare-label" style={{ right: 10 }}>
                {t.modalComp}
              </span>
            </div>
          )}
        </div>

        <div className="modal-footer-hint">{t.modalShortcuts}</div>
      </div>
    </div>
  );
}
