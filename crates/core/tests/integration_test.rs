use std::path::Path;
use std::process::Command;

use lopdf::{dictionary, Document, Object, Stream};
use minrasterpdf_core::adaptive::{AdaptivePageEncoded, AdaptiveStream};
use minrasterpdf_core::config::{
    CompressConfig, MaskCodecType, ModeType, PresetType, RgbBuf, TocItem,
};
use minrasterpdf_core::encoders::{
    encode_indexed_for_pdf, encode_jpeg_perceptual, encode_mask_1bit,
};
use minrasterpdf_core::morph::{morph_close_u8, resize_rgb, voronoi_fill_rgb};
use minrasterpdf_core::mrc::MrcPageEncoded;
use minrasterpdf_core::pdf_builder::{build_pdf_from_payloads, PageBody, PagePayload, RouteKind};
use minrasterpdf_core::{compress_pdf, verify_compressed_pdf};
use tempfile::tempdir;

fn make_synthetic_vector_pdf(path: &Path) {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();

    // Create a minimal font so original has extractable text
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });

    // Page 1: Portrait A4-like doc page with black text, red seal circle/rect, and gray border
    let p1_content = b"BT /F1 18 Tf 72 720 Td (Confidential Technical Specification v1.0) Tj ET\n\
                       BT /F1 11 Tf 72 680 Td (Section 1.1 Architecture & Security Review) Tj ET\n\
                       0.85 0.1 0.1 rg 450 650 70 70 re f\n\
                       0.1 0.1 0.1 RG 1 w 72 520 450 100 re S\n";
    let c1_id = doc.add_object(Stream::new(lopdf::Dictionary::new(), p1_content.to_vec()));
    let p1_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => Object::Reference(pages_id),
        "MediaBox" => vec![0.0.into(), 0.0.into(), Object::Real(595.0), Object::Real(842.0)],
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => Object::Reference(font_id) } },
        "Contents" => Object::Reference(c1_id),
    });

    // Page 2: Landscape PPT-like page with colored header banner and text
    let p2_content = b"0.08 0.35 0.78 rg 0 440 960 100 re f\n\
                       1 1 1 rg BT /F1 26 Tf 40 480 Td (minRasterPDF Architecture Overview) Tj ET\n\
                       0.15 0.15 0.15 rg BT /F1 14 Tf 40 360 Td (Pure Rust + PDFium + MozJPEG + SSIMULACRA2) Tj ET\n\
                       0.9 0.2 0.2 rg 40 120 220 120 re f\n";
    let c2_id = doc.add_object(Stream::new(lopdf::Dictionary::new(), p2_content.to_vec()));
    let p2_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => Object::Reference(pages_id),
        "MediaBox" => vec![0.0.into(), 0.0.into(), Object::Real(960.0), Object::Real(540.0)],
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => Object::Reference(font_id) } },
        "Contents" => Object::Reference(c2_id),
    });

    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Count" => 2i64,
            "Kids" => vec![Object::Reference(p1_id), Object::Reference(p2_id)],
        }),
    );

    // Attach 2-level bookmark outline
    let outlines_id = doc.new_object_id();
    let bm1_id = doc.new_object_id();
    let bm2_id = doc.new_object_id();
    let bm1_child_id = doc.new_object_id();

    doc.objects.insert(
        bm1_child_id,
        Object::Dictionary(dictionary! {
            "Title" => Object::string_literal("1.1 Sub-section"),
            "Parent" => Object::Reference(bm1_id),
            "Dest" => vec![Object::Reference(p1_id), Object::Name(b"Fit".to_vec())],
        }),
    );
    doc.objects.insert(
        bm1_id,
        Object::Dictionary(dictionary! {
            "Title" => Object::string_literal("1. Cover & Spec"),
            "Parent" => Object::Reference(outlines_id),
            "Next" => Object::Reference(bm2_id),
            "First" => Object::Reference(bm1_child_id),
            "Last" => Object::Reference(bm1_child_id),
            "Count" => 1i64,
            "Dest" => vec![Object::Reference(p1_id), Object::Name(b"Fit".to_vec())],
        }),
    );
    doc.objects.insert(
        bm2_id,
        Object::Dictionary(dictionary! {
            "Title" => Object::string_literal("2. Slide Overview"),
            "Parent" => Object::Reference(outlines_id),
            "Prev" => Object::Reference(bm1_id),
            "Dest" => vec![Object::Reference(p2_id), Object::Name(b"Fit".to_vec())],
        }),
    );
    doc.objects.insert(
        outlines_id,
        Object::Dictionary(dictionary! {
            "Type" => "Outlines",
            "First" => Object::Reference(bm1_id),
            "Last" => Object::Reference(bm2_id),
            "Count" => 3i64,
        }),
    );

    let cat_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => Object::Reference(pages_id),
        "Outlines" => Object::Reference(outlines_id),
    });
    doc.trailer.set("Root", Object::Reference(cat_id));
    doc.save(path).expect("save synthetic pdf");
}

#[test]
fn test_morph_and_voronoi_invariants() {
    let mut data = vec![255u8; 32 * 32 * 3];
    let mut holes = vec![false; 32 * 32];
    for y in 12..20 {
        for x in 12..20 {
            let idx = y * 32 + x;
            holes[idx] = true;
            data[idx * 3] = 0;
            data[idx * 3 + 1] = 0;
            data[idx * 3 + 2] = 0;
        }
    }
    let rgb = RgbBuf::new(32, 32, data);
    let filled = voronoi_fill_rgb(&rgb, &holes);
    for px in filled.data.chunks_exact(3) {
        assert_eq!(px, &[255, 255, 255]);
    }

    let mut gray = vec![240u8; 32 * 32];
    for x in 10..13 {
        gray[16 * 32 + x] = 20;
    }
    let closed = morph_close_u8(&gray, 32, 32, 4);
    assert_eq!(closed[16 * 32 + 11], 240);

    let small = resize_rgb(&filled, 16, 16);
    assert_eq!(small.width, 16);
    assert_eq!(small.height, 16);
}

#[test]
fn test_mask_and_indexed_polarity_cross_engine() {
    let dir = tempdir().unwrap();

    // 1. Test CCITT4 and Flate 1-bit masks: black square on white background
    let mut mask = vec![false; 64 * 64];
    for y in 16..48 {
        for x in 16..48 {
            mask[y * 64 + x] = true;
        }
    }

    for codec in [MaskCodecType::Ccitt4, MaskCodecType::Flate] {
        let mres = encode_mask_1bit(&mask, 64, 64, codec).unwrap();
        let payload = PagePayload {
            page_index: 0,
            width_pt: 64.0,
            height_pt: 64.0,
            route: RouteKind::MrcBwOnly,
            body: PageBody::Mrc(MrcPageEncoded {
                width: 64,
                height: 64,
                mask: mres,
                bg_jpeg: None,
                bg_width: 0,
                bg_height: 0,
                bg_ssim: None,
            }),
        };
        let pdf_path = dir.path().join(format!("mask_{codec:?}.pdf"));
        build_pdf_from_payloads(&[payload], &pdf_path, &[]).unwrap();

        // Check qpdf if installed
        if let Ok(q) = Command::new("qpdf").arg("--check").arg(&pdf_path).output() {
            assert!(
                q.status.success(),
                "qpdf failed for {codec:?}: {}",
                String::from_utf8_lossy(&q.stderr)
            );
        }
        // Check rendered pixel polarity via PDFium directly
        let pdfium = minrasterpdf_core::renderer::create_pdfium().unwrap();
        let doc = pdfium.load_pdf_from_file(&pdf_path, None).unwrap();
        let (rgb, _, _) = minrasterpdf_core::renderer::render_page_rgb(&doc, 0, 72).unwrap();
        let corner = &rgb.data[(4 * 64 + 4) * 3..(4 * 64 + 4) * 3 + 3];
        let center = &rgb.data[(32 * 64 + 32) * 3..(32 * 64 + 32) * 3 + 3];
        assert!(
            corner[0] > 245 && corner[1] > 245 && corner[2] > 245,
            "corner not white for {codec:?}: {corner:?}"
        );
        assert!(
            center[0] < 15 && center[1] < 15 && center[2] < 15,
            "center not black for {codec:?}: {center:?}"
        );
    }

    // 2. Test Indexed PDF stream (Predictor=12/1) + Perceptual JPEG
    let mut img = vec![240u8; 64 * 64 * 3];
    for y in 16..48 {
        for x in 16..48 {
            let off = (y * 64 + x) * 3;
            img[off] = 180;
            img[off + 1] = 40;
            img[off + 2] = 40;
        }
    }
    let rgb = RgbBuf::new(64, 64, img);
    let idx = encode_indexed_for_pdf(&rgb).unwrap().unwrap();
    assert!(idx.ssim >= 90.0);

    let jres = encode_jpeg_perceptual(&rgb, 75.0, 45, 94, 5, true).unwrap();
    assert!(jres.ssim >= 75.0);

    let payload = PagePayload {
        page_index: 0,
        width_pt: 64.0,
        height_pt: 64.0,
        route: RouteKind::AdaptivePpt,
        body: PageBody::Adaptive(AdaptivePageEncoded {
            width: 64,
            height: 64,
            ssim: idx.ssim,
            detail: "indexed".into(),
            stream: AdaptiveStream::Indexed(idx),
        }),
    };
    let idx_pdf = dir.path().join("indexed.pdf");
    build_pdf_from_payloads(
        &[payload],
        &idx_pdf,
        &[TocItem {
            level: 1,
            title: "测试书签".into(),
            page_index: 0,
        }],
    )
    .unwrap();

    if let Ok(q) = Command::new("qpdf").arg("--check").arg(&idx_pdf).output() {
        assert!(
            q.status.success(),
            "qpdf failed on indexed: {}",
            String::from_utf8_lossy(&q.stderr)
        );
    }
    let pdfium = minrasterpdf_core::renderer::create_pdfium().unwrap();
    let doc = pdfium.load_pdf_from_file(&idx_pdf, None).unwrap();
    let toc = minrasterpdf_core::renderer::extract_toc_from_doc(&doc);
    assert_eq!(toc.len(), 1);
    assert_eq!(toc[0].title, "测试书签");
    let (r_rgb, _, _) = minrasterpdf_core::renderer::render_page_rgb(&doc, 0, 72).unwrap();
    let red_px = &r_rgb.data[(32 * 64 + 32) * 3..(32 * 64 + 32) * 3 + 3];
    assert!(
        red_px[0] > 160 && red_px[1] < 60 && red_px[2] < 60,
        "red mismatch: {red_px:?}"
    );
}

#[test]
fn test_end_to_end_dual_route_and_anticopy() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("src.pdf");
    make_synthetic_vector_pdf(&src);

    // Route 1: DocMrc
    let out_mrc = dir.path().join("out_mrc.pdf");
    let cfg1 = CompressConfig {
        mode: ModeType::DocMrc,
        preset: PresetType::Screen,
        mask_codec: MaskCodecType::Auto,
        watermark: Some("CONFIDENTIAL".into()),
        ..Default::default()
    };
    let sum1 = compress_pdf(&src, &out_mrc, &cfg1, None, None, |_| {}).unwrap();
    assert_eq!(sum1.pages_processed, 2);
    assert_eq!(sum1.bookmarks_preserved, 3);

    let rep1 = verify_compressed_pdf(&src, &out_mrc, None, 120).unwrap();
    assert_eq!(rep1.font_objects_count, 0);
    assert_eq!(rep1.extracted_text_chars, 0);
    assert_eq!(rep1.comp_bookmarks, 3);

    if let Ok(q) = Command::new("qpdf").arg("--check").arg(&out_mrc).output() {
        assert!(
            q.status.success(),
            "qpdf failed on out_mrc: {}",
            String::from_utf8_lossy(&q.stderr)
        );
    }
    if let Ok(pt) = Command::new("pdftotext").arg(&out_mrc).arg("-").output() {
        let chars: String = String::from_utf8_lossy(&pt.stdout)
            .split_whitespace()
            .collect();
        assert_eq!(
            chars.len(),
            0,
            "pdftotext extracted unexpected text: {chars}"
        );
    }

    // Route 2: PptAdaptive
    let out_ppt = dir.path().join("out_ppt.pdf");
    let cfg2 = CompressConfig {
        mode: ModeType::PptAdaptive,
        preset: PresetType::Screen,
        ..Default::default()
    };
    let sum2 = compress_pdf(&src, &out_ppt, &cfg2, None, None, |_| {}).unwrap();
    assert_eq!(sum2.pages_processed, 2);
    let rep2 = verify_compressed_pdf(&src, &out_ppt, None, 120).unwrap();
    assert_eq!(rep2.font_objects_count, 0);
    assert_eq!(rep2.extracted_text_chars, 0);
    assert!(
        rep2.page_results.iter().all(|p| p.ssim2 >= 65.0),
        "low ssim2: {:?}",
        rep2.page_results
    );
}

#[test]
fn test_cjk_watermark_rendering() {
    use minrasterpdf_core::watermark::apply_watermark;

    let mut buf = RgbBuf {
        width: 960,
        height: 640,
        data: vec![255u8; 960 * 640 * 3],
    };
    apply_watermark(&mut buf, "内部资料 禁止复制 Confidential 2026");

    let darkened_pixels = buf.data.chunks_exact(3).filter(|px| px[0] < 252).count();
    let too_dark_pixels = buf.data.chunks_exact(3).filter(|px| px[0] < 210).count();
    assert!(
        darkened_pixels > 3000,
        "Expected watermark coverage across page, got {darkened_pixels} pixels"
    );
    assert_eq!(
        too_dark_pixels, 0,
        "Watermark should remain subtle (>210 luma) to avoid interfering with 1-bit text mask"
    );

    if let Ok(scratch_dir) = std::env::var("MINRASTER_SCRATCH_DIR") {
        let out_png = std::path::Path::new(&scratch_dir).join("wm_cjk_test.png");
        let img = image::RgbImage::from_raw(buf.width, buf.height, buf.data).unwrap();
        img.save(&out_png).unwrap();
    }
}

#[test]
fn test_streaming_overlay_watermark_zero_bloat_and_qpdf_pass() {
    use minrasterpdf_core::config::{WatermarkDensity, WatermarkMode, WatermarkStrength};

    let dir = tempdir().unwrap();
    let src = dir.path().join("src.pdf");
    make_synthetic_vector_pdf(&src);

    let out_no_wm = dir.path().join("no_wm.pdf");
    let cfg_plain = CompressConfig {
        mode: ModeType::DocMrc,
        preset: PresetType::Screen,
        ..Default::default()
    };
    compress_pdf(&src, &out_no_wm, &cfg_plain, None, None, |_| {}).unwrap();

    let out_overlay = dir.path().join("overlay_wm.pdf");
    let cfg_overlay = CompressConfig {
        mode: ModeType::DocMrc,
        preset: PresetType::Screen,
        watermark: Some("内部资料 禁止复制".into()),
        watermark_mode: WatermarkMode::Overlay,
        watermark_strength: WatermarkStrength::Medium,
        watermark_density: WatermarkDensity::Normal,
        ..Default::default()
    };
    let sum = compress_pdf(&src, &out_overlay, &cfg_overlay, None, None, |_| {}).unwrap();
    assert_eq!(sum.pages_processed, 2);
    assert_eq!(sum.font_objects_count, 0);
    assert_eq!(sum.extracted_text_chars, 0);

    // Overlay mode keeps total watermark overhead small (single shared SMask, not bloating MRC pages).
    let plain_len = std::fs::metadata(&out_no_wm).unwrap().len();
    let overlay_len = std::fs::metadata(&out_overlay).unwrap().len();
    assert!(
        overlay_len <= plain_len + 80 * 1024,
        "Overlay watermark bloated output excessively: plain={plain_len}, overlay={overlay_len}"
    );

    if let Ok(q) = Command::new("qpdf")
        .arg("--check")
        .arg(&out_overlay)
        .output()
    {
        assert!(
            q.status.success(),
            "qpdf failed on overlay watermark PDF: {}",
            String::from_utf8_lossy(&q.stderr)
        );
    }
    let rep = verify_compressed_pdf(&src, &out_overlay, None, 120).unwrap();
    assert_eq!(rep.font_objects_count, 0);
    assert_eq!(rep.extracted_text_chars, 0);
}

#[test]
fn test_atomic_write_cancel_preserves_existing_output() {
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    let dir = tempdir().unwrap();
    let src = dir.path().join("src.pdf");
    make_synthetic_vector_pdf(&src);

    let out_existing = dir.path().join("existing.pdf");
    std::fs::write(&out_existing, b"EXISTING_VALID_SENTINEL").unwrap();

    let cancel = Arc::new(AtomicBool::new(true));
    let cfg = CompressConfig::default();
    let err = compress_pdf(&src, &out_existing, &cfg, None, Some(cancel), |_| {}).unwrap_err();
    assert_eq!(err.code(), "CANCELLED");

    // Existing file must remain untouched when cancelled, and no stray .tmp files left.
    assert_eq!(
        std::fs::read(&out_existing).unwrap(),
        b"EXISTING_VALID_SENTINEL"
    );
    let stray_tmp: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".minraster.tmp"))
        .collect();
    assert!(stray_tmp.is_empty(), "Stray temp files left: {stray_tmp:?}");
}

#[test]
fn test_max_edge_px_guard_for_oversized_page() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("huge.pdf");
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let content_id = doc.add_object(Stream::new(
        lopdf::Dictionary::new(),
        b"0.2 0.4 0.8 rg 100 100 500 500 re f\n".to_vec(),
    ));
    // Giant A0-like engineering page: 2880pt x 2880pt (~1000mm x 1000mm)
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => Object::Reference(pages_id),
        "MediaBox" => vec![0.0.into(), 0.0.into(), Object::Real(2880.0), Object::Real(2880.0)],
        "Resources" => lopdf::Dictionary::new(),
        "Contents" => Object::Reference(content_id),
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Count" => 1i64,
            "Kids" => vec![Object::Reference(page_id)],
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => Object::Reference(pages_id),
    });
    doc.trailer.set("Root", Object::Reference(catalog_id));
    doc.save(&src).unwrap();

    let pdfium = minrasterpdf_core::renderer::create_pdfium().unwrap();
    let _guard = minrasterpdf_core::lock_pdfium();
    let loaded = pdfium.load_pdf_from_file(&src, None).unwrap();
    let (rgb, _, _) =
        minrasterpdf_core::renderer::render_page_rgb_bounded(&loaded, 0, 250, 1200).unwrap();
    assert!(
        rgb.width <= 1200 && rgb.height <= 1200,
        "Edge guard failed: {}x{}",
        rgb.width,
        rgb.height
    );
}
