use std::io::Write as _;
use std::path::PathBuf;
use std::sync::OnceLock;

use ab_glyph::{point, Font, FontArc, PxScale, ScaleFont as _};
use flate2::{write::ZlibEncoder, Compression};

use crate::config::{RgbBuf, WatermarkDensity, WatermarkStrength};

static SYSTEM_FONT: OnceLock<Option<FontArc>> = OnceLock::new();

#[derive(Debug, Clone)]
pub struct WatermarkOptions<'a> {
    pub text: &'a str,
    pub strength: WatermarkStrength,
    pub density: WatermarkDensity,
}

#[derive(Debug, Clone)]
pub struct WatermarkOverlayAsset {
    pub width: u32,
    pub height: u32,
    pub alpha: f32,
    pub smask_flate: Vec<u8>,
}

fn candidate_font_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(custom) = std::env::var("MINRASTERPDF_WATERMARK_FONT") {
        let p = PathBuf::from(custom);
        if p.is_file() {
            paths.push(p);
        }
    }

    #[cfg(target_os = "macos")]
    {
        for p in [
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "/System/Library/Fonts/STHeiti Medium.ttc",
            "/System/Library/Fonts/STHeiti Light.ttc",
            "/System/Library/Fonts/PingFang.ttc",
            "/System/Library/Fonts/Supplemental/Songti.ttc",
            "/Library/Fonts/Arial Unicode.ttf",
        ] {
            paths.push(PathBuf::from(p));
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(win_dir) = std::env::var("WINDIR") {
            let fonts = PathBuf::from(win_dir).join("Fonts");
            for name in [
                "msyh.ttc",
                "msyhbd.ttc",
                "simhei.ttf",
                "simsun.ttc",
                "segoeui.ttf",
            ] {
                paths.push(fonts.join(name));
            }
        }
        for p in [
            r"C:\Windows\Fonts\msyh.ttc",
            r"C:\Windows\Fonts\simhei.ttf",
            r"C:\Windows\Fonts\simsun.ttc",
        ] {
            paths.push(PathBuf::from(p));
        }
    }

    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        for p in [
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
            "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ] {
            paths.push(PathBuf::from(p));
        }
    }

    paths
}

fn load_system_font() -> Option<&'static FontArc> {
    SYSTEM_FONT
        .get_or_init(|| {
            let mut fallback: Option<FontArc> = None;
            for path in candidate_font_paths() {
                if !path.is_file() {
                    continue;
                }
                let Ok(bytes) = std::fs::read(&path) else {
                    continue;
                };
                let Ok(font) = FontArc::try_from_vec(bytes) else {
                    continue;
                };
                if font.glyph_id('中').0 != 0 || font.glyph_id('内').0 != 0 {
                    return Some(font);
                }
                if fallback.is_none() {
                    fallback = Some(font);
                }
            }
            fallback
        })
        .as_ref()
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        '.' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100,
        ],
        ' ' => [0; 7],
        _ => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111,
        ],
    }
}

struct MaskTile {
    width: usize,
    height: usize,
    cov: Vec<f32>,
}

fn rasterize_text_with_font(font: &FontArc, text: &str, px_size: f32) -> Option<MaskTile> {
    let scale = PxScale::from(px_size);
    let scaled = font.as_scaled(scale);
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return None;
    }

    let ascent = scaled.ascent();
    let descent = scaled.descent();
    let mut cursor_x = 4.0f32;
    let baseline_y = ascent + 4.0;
    let mut glyphs = Vec::with_capacity(chars.len());
    let mut prev_id = None;

    for ch in chars {
        let gid = font.glyph_id(ch);
        if let Some(prev) = prev_id {
            cursor_x += scaled.kern(prev, gid);
        }
        if gid.0 != 0 {
            let g = gid.with_scale_and_position(scale, point(cursor_x, baseline_y));
            if let Some(outlined) = font.outline_glyph(g) {
                glyphs.push(outlined);
            }
            cursor_x += scaled.h_advance(gid);
        } else if ch.is_whitespace() {
            cursor_x += px_size * 0.35;
        } else {
            cursor_x += px_size * 0.55;
        }
        prev_id = Some(gid);
    }

    if glyphs.is_empty() {
        return None;
    }

    let width = (cursor_x.ceil() as usize + 8).max(16);
    let height = ((ascent - descent).ceil() as usize + 8).max(16);
    let mut cov = vec![0.0f32; width * height];

    for outlined in glyphs {
        let bounds = outlined.px_bounds();
        let ox = bounds.min.x as i32;
        let oy = bounds.min.y as i32;
        outlined.draw(|gx, gy, c| {
            let x = ox + gx as i32;
            let y = oy + gy as i32;
            if x >= 0 && y >= 0 && (x as usize) < width && (y as usize) < height {
                let idx = (y as usize) * width + (x as usize);
                if c > cov[idx] {
                    cov[idx] = c;
                }
            }
        });
    }

    Some(MaskTile { width, height, cov })
}

fn rasterize_text_bitmap_fallback(text: &str, px_size: f32) -> Option<MaskTile> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let scale = (px_size / 7.0).round().max(2.0) as usize;
    let adv = 6 * scale;
    let width = chars.len() * adv;
    let height = 7 * scale;
    let mut cov = vec![0.0f32; width * height];

    for (ci, &ch) in chars.iter().enumerate() {
        let bitmap = glyph_5x7(ch);
        let gx0 = ci * adv;
        for (row_idx, &row_bits) in bitmap.iter().enumerate() {
            for col in 0..5 {
                if (row_bits >> (4 - col)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let x = gx0 + col * scale + sx;
                            let y = row_idx * scale + sy;
                            if x < width && y < height {
                                cov[y * width + x] = 1.0;
                            }
                        }
                    }
                }
            }
        }
    }

    Some(MaskTile { width, height, cov })
}

#[inline]
fn sample_tile_bilinear(tile: &MaskTile, x: f32, y: f32) -> f32 {
    if x < 0.0 || y < 0.0 || x >= (tile.width as f32 - 1.0) || y >= (tile.height as f32 - 1.0) {
        return 0.0;
    }
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let x1 = (x0 + 1).min(tile.width - 1);
    let y1 = (y0 + 1).min(tile.height - 1);

    let c00 = tile.cov[y0 * tile.width + x0];
    let c10 = tile.cov[y0 * tile.width + x1];
    let c01 = tile.cov[y1 * tile.width + x0];
    let c11 = tile.cov[y1 * tile.width + x1];

    let top = c00 + (c10 - c00) * fx;
    let bot = c01 + (c11 - c01) * fx;
    top + (bot - top) * fy
}

struct TileGrid {
    tile: MaskTile,
    cos_a: f32,
    sin_a: f32,
    rot_w: i32,
    rot_h: i32,
    step_x: i32,
    step_y: i32,
}

fn build_tile_and_grid(
    img_w: u32,
    img_h: u32,
    text: &str,
    density: WatermarkDensity,
) -> Option<TileGrid> {
    let trimmed = text.trim();
    if trimmed.is_empty() || img_w < 32 || img_h < 32 {
        return None;
    }
    let short_side = img_w.min(img_h) as f32;
    let px_size = (short_side * 0.032).clamp(22.0, 52.0);
    let tile = if let Some(font) = load_system_font() {
        rasterize_text_with_font(font, trimmed, px_size)
            .or_else(|| rasterize_text_bitmap_fallback(trimmed, px_size))
    } else {
        rasterize_text_bitmap_fallback(trimmed, px_size)
    }?;

    let angle = -28.0_f32.to_radians();
    let cos_a = angle.cos();
    let sin_a = angle.sin();
    let tw = tile.width as f32;
    let th = tile.height as f32;
    let rot_w = (tw * cos_a.abs() + th * sin_a.abs()).ceil() as i32;
    let rot_h = (tw * sin_a.abs() + th * cos_a.abs()).ceil() as i32;

    let (gap_x_mul, gap_y_mul, min_x, min_y) = match density {
        WatermarkDensity::Sparse => (4.5, 6.0, 340, 280),
        WatermarkDensity::Normal => (2.8, 3.8, 260, 200),
        WatermarkDensity::Dense => (1.5, 2.2, 190, 140),
    };
    let step_x = (rot_w + (px_size * gap_x_mul) as i32).max(min_x);
    let step_y = (rot_h + (px_size * gap_y_mul) as i32).max(min_y);

    Some(TileGrid {
        tile,
        cos_a,
        sin_a,
        rot_w,
        rot_h,
        step_x,
        step_y,
    })
}

fn fill_tile_coverage<F: FnMut(usize, usize, f32)>(
    img_w: u32,
    img_h: u32,
    grid: &TileGrid,
    mut plot: F,
) {
    let half_w = grid.tile.width as f32 * 0.5;
    let half_h = grid.tile.height as f32 * 0.5;
    let iw = img_w as i32;
    let ih = img_h as i32;

    let mut row_idx = 0i32;
    let mut cy = grid.step_y / 3;
    while cy < ih + grid.rot_h {
        let row_shift = if row_idx % 2 == 1 { grid.step_x / 2 } else { 0 };
        let mut cx = -row_shift + grid.step_x / 3;
        while cx < iw + grid.rot_w {
            let x_start = (cx - grid.rot_w / 2 - 2).max(0);
            let x_end = (cx + grid.rot_w / 2 + 2).min(iw - 1);
            let y_start = (cy - grid.rot_h / 2 - 2).max(0);
            let y_end = (cy + grid.rot_h / 2 + 2).min(ih - 1);

            for py in y_start..=y_end {
                let dy = (py - cy) as f32;
                for px in x_start..=x_end {
                    let dx = (px - cx) as f32;
                    let tx = dx * grid.cos_a + dy * grid.sin_a + half_w;
                    let ty = -dx * grid.sin_a + dy * grid.cos_a + half_h;
                    let cov = sample_tile_bilinear(&grid.tile, tx, ty);
                    if cov > 0.02 {
                        plot(px as usize, py as usize, cov);
                    }
                }
            }
            cx += grid.step_x;
        }
        cy += grid.step_y;
        row_idx += 1;
    }
}

/// Burn anti-aliased diagonal watermark pixels directly into an RGB buffer.
pub fn apply_watermark_with_options(rgb: &mut RgbBuf, opts: &WatermarkOptions<'_>) {
    let Some(grid) = build_tile_and_grid(rgb.width, rgb.height, opts.text, opts.density) else {
        return;
    };

    let wm_gray = 132.0f32;
    let max_alpha = opts.strength.alpha();
    let stride = rgb.width as usize;

    fill_tile_coverage(rgb.width, rgb.height, &grid, |px, py, cov| {
        let a = (cov * max_alpha).min(max_alpha);
        let inv_a = 1.0 - a;
        let off = (py * stride + px) * 3;
        rgb.data[off] = (rgb.data[off] as f32 * inv_a + wm_gray * a) as u8;
        rgb.data[off + 1] = (rgb.data[off + 1] as f32 * inv_a + wm_gray * a) as u8;
        rgb.data[off + 2] = (rgb.data[off + 2] as f32 * inv_a + wm_gray * a) as u8;
    });
}

/// Backward-compatible wrapper with Light strength & Normal density.
pub fn apply_watermark(rgb: &mut RgbBuf, text: &str) {
    apply_watermark_with_options(
        rgb,
        &WatermarkOptions {
            text,
            strength: WatermarkStrength::Light,
            density: WatermarkDensity::Normal,
        },
    );
}

/// Build a single compact 8-bit grayscale SMask overlay shared once across the whole PDF.
pub fn build_watermark_overlay_asset(
    ref_width_pt: f32,
    ref_height_pt: f32,
    opts: &WatermarkOptions<'_>,
) -> Option<WatermarkOverlayAsset> {
    let trimmed = opts.text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let max_pt = ref_width_pt.max(ref_height_pt).max(1.0);
    let scale = (960.0 / max_pt).clamp(0.4, 2.0);
    let w = ((ref_width_pt * scale).round() as u32).clamp(320, 1100);
    let h = ((ref_height_pt * scale).round() as u32).clamp(320, 1100);

    let grid = build_tile_and_grid(w, h, trimmed, opts.density)?;

    let mut mask = vec![0u8; (w as usize) * (h as usize)];
    let stride = w as usize;
    fill_tile_coverage(w, h, &grid, |px, py, cov| {
        let v = (cov * 255.0).round().clamp(0.0, 255.0) as u8;
        let idx = py * stride + px;
        if v > mask[idx] {
            mask[idx] = v;
        }
    });

    let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
    if enc.write_all(&mask).is_err() {
        return None;
    }
    let Ok(smask_flate) = enc.finish() else {
        return None;
    };

    Some(WatermarkOverlayAsset {
        width: w,
        height: h,
        alpha: opts.strength.alpha(),
        smask_flate,
    })
}
