import { useCallback, useEffect, useRef, useState } from "react";
import { ChevronLeft, ChevronRight, ShieldCheck, X } from "lucide-react";
import { renderComparePair, parseIpcError, type ComparePreviewResponse } from "../ipc/client";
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
  const [data, setData] = useState<ComparePreviewResponse | null>(null);

  const stageRef = useRef<HTMLDivElement | null>(null);
  const draggingRef = useRef(false);

  useEffect(() => {
    setJumpInput(String(page));
  }, [page]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  useEffect(() => {
    let alive = true;
    setLoading(true);
    setErrMsg(null);
    renderComparePair(origPath, compPath, page)
      .then((res) => {
        if (alive) {
          setData(res);
        }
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

  const totalPages = data?.total_pages ?? 1;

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
            <span className="badge badge-ok">
              <ShieldCheck size={14} />
              {t.modalAntiCopy}
            </span>
            <button type="button" className="btn btn-sm" onClick={onClose} aria-label={t.modalClose}>
              <X size={15} />
              {t.modalClose}
            </button>
          </div>
        </div>

        <div className="modal-toolbar">
          <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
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
          </div>

          <div style={{ display: "flex", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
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

            {data && (
              <span className="badge badge-info tabular-nums">
                SSIMULACRA2: {data.ssim2.toFixed(2)} ({data.width}×{data.height})
              </span>
            )}

            <label
              className="tabular-nums"
              style={{ fontSize: 12, display: "flex", alignItems: "center", gap: 8 }}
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
          {!loading && data && (
            <div
              ref={stageRef}
              className={`compare-stage ${zoomClass}`}
              style={
                zoom === "100"
                  ? { width: data.width }
                  : zoom === "200"
                    ? { width: data.width * 2 }
                    : undefined
              }
              onMouseDown={(e) => {
                draggingRef.current = true;
                updateSplitFromClientX(e.clientX);
              }}
            >
              <img src={data.comp_data_url} alt={t.modalComp} draggable={false} />
              <div
                className="compare-overlay"
                style={{ clipPath: `inset(0 ${100 - splitPct}% 0 0)` }}
              >
                <img src={data.orig_data_url} alt={t.modalOrig} draggable={false} />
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
      </div>
    </div>
  );
}
