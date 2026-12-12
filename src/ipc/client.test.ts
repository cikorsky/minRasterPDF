import { describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import {
  DEFAULT_SETTINGS,
  GITHUB_REPO_URL,
  buildCsvReport,
  buildDefaultOutputPath,
  computeSavingsPct,
  formatBytes,
  loadSettings,
  openGitHubRepo,
  parseCompareBinaryFrame,
  parseIpcError,
  renderComparePairBinary,
  saveSettings,
} from "./client";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

describe("minRasterPDF IPC utilities", () => {
  it("formats byte sizes cleanly", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(512)).toBe("512.0 B");
    expect(formatBytes(1024 * 1024 * 18.5)).toBe("18.5 MB");
  });

  it("computes compression savings accurately", () => {
    expect(computeSavingsPct(1000, 200)).toBe("-80.0%");
    expect(computeSavingsPct(100, 120)).toBe("+20.0%");
  });

  it("builds safe default output path with custom suffix and preserved folder tree", () => {
    expect(buildDefaultOutputPath("/docs/spec.pdf", null)).toBe("/docs/spec_minraster.pdf");
    expect(buildDefaultOutputPath("/docs/spec.pdf", "/out/")).toBe("/out/spec_minraster.pdf");
    expect(buildDefaultOutputPath("C:\\docs\\deck.PDF", "D:\\out", "_seal")).toBe(
      "D:\\out\\deck_seal.pdf",
    );
    expect(
      buildDefaultOutputPath("/src/sub/a.pdf", "/out", "_minraster", "../../sub/a.pdf", true),
    ).toBe("/out/sub/a_minraster.pdf");
  });

  it("decodes structured Rust IPC errors", () => {
    const parsed = parseIpcError({ code: "UNSAFE_OUTPUT_PATH", message: "blocked" });
    expect(parsed.code).toBe("UNSAFE_OUTPUT_PATH");
    expect(parsed.message).toBe("blocked");
  });

  it("decodes binary compare preview frames without base64 overhead", async () => {
    const meta = JSON.stringify({
      page_1based: 2,
      total_pages: 10,
      width: 800,
      height: 600,
      ssim2: 78.4,
      font_objects_count: 0,
      extracted_text_chars: 0,
      bookmarks: [{ level: 1, title: "Intro", page_index: 0 }],
    });
    const metaBytes = new TextEncoder().encode(meta);
    const origPng = new Uint8Array([137, 80, 78, 71]);
    const compPng = new Uint8Array([137, 80, 78, 71, 13, 10]);

    const frame = new Uint8Array(8 + metaBytes.length + origPng.length + compPng.length);
    const dv = new DataView(frame.buffer);
    dv.setUint32(0, metaBytes.length, true);
    frame.set(metaBytes, 4);
    dv.setUint32(4 + metaBytes.length, origPng.length, true);
    frame.set(origPng, 8 + metaBytes.length);
    frame.set(compPng, 8 + metaBytes.length + origPng.length);

    vi.mocked(invoke).mockResolvedValueOnce(frame.buffer);
    const parsed = await renderComparePairBinary("/a.pdf", "/b.pdf", 2);
    expect(invoke).toHaveBeenCalledWith("render_compare_pair_bin", {
      origPath: "/a.pdf",
      compPath: "/b.pdf",
      pageNumber: 2,
    });
    expect(parsed.meta.page_1based).toBe(2);
    expect(parsed.meta.font_objects_count).toBe(0);
    expect(parsed.meta.bookmarks).toHaveLength(1);
    expect(parsed.origBlob.size).toBe(4);
    expect(parsed.compBlob.size).toBe(6);

    expect(() => parseCompareBinaryFrame(new Uint8Array([1, 2]))).toThrow();
  });

  it("persists and loads workbench settings safely", () => {
    const mem: Record<string, string> = {};
    vi.stubGlobal("localStorage", {
      getItem: (k: string) => mem[k] ?? null,
      setItem: (k: string, v: string) => {
        mem[k] = v;
      },
    });
    saveSettings({ ...DEFAULT_SETTINGS, preset: "print", watermarkStrength: "strong" });
    const loaded = loadSettings();
    expect(loaded.preset).toBe("print");
    expect(loaded.watermarkStrength).toBe("strong");
    vi.unstubAllGlobals();
  });

  it("builds valid CSV quality reports", () => {
    const csv = buildCsvReport([
      {
        fileName: "a,b.pdf",
        inputPath: "/in/a,b.pdf",
        outputPath: "/out/a,b_minraster.pdf",
        sourceType: "vector",
        route: "doc-mrc",
        origBytes: 1000,
        outputBytes: 400,
        avgKbPerPage: 55.5,
        pages: 8,
        bookmarks: 3,
        fontObjects: 0,
        extractedTextChars: 0,
        status: "done",
        elapsedSec: 1.25,
      },
    ]);
    expect(csv).toContain('"a,b.pdf"');
    expect(csv).toContain("-60.0%");
    expect(csv).toContain("55.50");
  });

  it("points GitHub helper to the canonical repository URL", async () => {
    expect(GITHUB_REPO_URL).toBe("https://github.com/cikorsky/minRasterPDF");
    const openSpy = vi.fn();
    vi.stubGlobal("window", { open: openSpy });
    await openGitHubRepo();
    expect(openSpy).toHaveBeenCalledWith(
      "https://github.com/cikorsky/minRasterPDF",
      "_blank",
      "noopener,noreferrer",
    );
    vi.unstubAllGlobals();
  });
});
