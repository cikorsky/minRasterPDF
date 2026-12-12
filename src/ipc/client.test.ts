import { describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import {
  GITHUB_REPO_URL,
  buildDefaultOutputPath,
  computeSavingsPct,
  formatBytes,
  openGitHubRepo,
  parseIpcError,
  renderComparePair,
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

  it("builds safe default output path without overwriting source", () => {
    expect(buildDefaultOutputPath("/docs/spec.pdf", null)).toBe("/docs/spec_minraster.pdf");
    expect(buildDefaultOutputPath("/docs/spec.pdf", "/out/")).toBe("/out/spec_minraster.pdf");
    expect(buildDefaultOutputPath("C:\\docs\\deck.PDF", "D:\\out")).toBe(
      "D:\\out\\deck_minraster.pdf",
    );
  });

  it("decodes structured Rust IPC errors", () => {
    const parsed = parseIpcError({ code: "UNSAFE_OUTPUT_PATH", message: "blocked" });
    expect(parsed.code).toBe("UNSAFE_OUTPUT_PATH");
    expect(parsed.message).toBe("blocked");
  });

  it("sends pageNumber camelCase arg matching Tauri v2 render_compare_pair signature", async () => {
    vi.mocked(invoke).mockResolvedValueOnce({
      page_1based: 3,
      total_pages: 10,
      width: 100,
      height: 100,
      ssim2: 80,
      orig_data_url: "data:image/png;base64,",
      comp_data_url: "data:image/png;base64,",
    });
    await renderComparePair("/a.pdf", "/b.pdf", 3);
    expect(invoke).toHaveBeenCalledWith("render_compare_pair", {
      origPath: "/a.pdf",
      compPath: "/b.pdf",
      pageNumber: 3,
    });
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
