import { useEffect, useRef } from "react";
import type { WatermarkDensityType, WatermarkStrengthType } from "../ipc/client";

interface WatermarkPreviewProps {
  text: string;
  strength: WatermarkStrengthType;
  density: WatermarkDensityType;
  caption: string;
}

export function WatermarkPreview({
  text,
  strength,
  density,
  caption,
}: WatermarkPreviewProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const w = canvas.width;
    const h = canvas.height;
    ctx.clearRect(0, 0, w, h);

    // Draw miniature paper background + faux paragraph bars
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(0, 0, w, h);

    ctx.fillStyle = "#e8eaed";
    ctx.fillRect(14, 14, w * 0.45, 5);
    ctx.fillStyle = "#f1f3f4";
    ctx.fillRect(14, 26, w * 0.82, 4);
    ctx.fillRect(14, 34, w * 0.74, 4);
    ctx.fillRect(14, 42, w * 0.62, 4);
    ctx.fillRect(14, 54, w * 0.78, 4);
    ctx.fillRect(14, 62, w * 0.69, 4);

    // Subtle red seal accent
    ctx.strokeStyle = "rgba(197, 34, 31, 0.45)";
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.arc(w - 26, h - 22, 10, 0, Math.PI * 2);
    ctx.stroke();

    const label = text.trim();
    if (!label) return;

    const alpha =
      strength === "strong" ? 0.28 : strength === "medium" ? 0.19 : 0.12;
    const stepX = density === "dense" ? 78 : density === "sparse" ? 132 : 102;
    const stepY = density === "dense" ? 36 : density === "sparse" ? 64 : 48;

    ctx.save();
    ctx.fillStyle = `rgba(95, 99, 104, ${alpha})`;
    ctx.font =
      '600 10.5px "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", sans-serif';
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";

    const angle = (-28 * Math.PI) / 180;
    let row = 0;
    for (let cy = 12; cy <= h + 24; cy += stepY) {
      const shift = row % 2 === 1 ? stepX / 2 : 0;
      for (let cx = -shift + 24; cx <= w + 40; cx += stepX) {
        ctx.save();
        ctx.translate(cx, cy);
        ctx.rotate(angle);
        ctx.fillText(label, 0, 0);
        ctx.restore();
      }
      row += 1;
    }
    ctx.restore();
  }, [text, strength, density]);

  return (
    <div className="wm-preview-box" aria-label={caption}>
      <canvas ref={canvasRef} width={220} height={82} className="wm-preview-canvas" />
      <span className="wm-preview-caption">{caption}</span>
    </div>
  );
}
