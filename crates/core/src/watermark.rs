use std::path::PathBuf;
use std::sync::OnceLock;

use ab_glyph::{point, Font, FontArc, PxScale, ScaleFont as _};

use crate::config::RgbBuf;

static SYSTEM_FONT: OnceLock<Option<FontArc>> = OnceLock::new();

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
                // Prefer a font that contains CJK ideographs.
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
            // Fallback space rather than drawing ugly replacement boxes.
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

/// Apply subtle anti-aliased diagonal watermark across the RGB page (supports CJK + ASCII).
pub fn apply_watermark(rgb: &mut RgbBuf, text: &str) {
    let trimmed = text.trim();
    if trimmed.is_empty() || rgb.width < 32 || rgb.height < 32 {
        return;
    }

    let short_side = rgb.width.min(rgb.height) as f32;
    let px_size = (short_side * 0.032).clamp(22.0, 52.0);

    let tile = if let Some(font) = load_system_font() {
        rasterize_text_with_font(font, trimmed, px_size)
            .or_else(|| rasterize_text_bitmap_fallback(trimmed, px_size))
    } else {
        rasterize_text_bitmap_fallback(trimmed, px_size)
    };

    let Some(tile) = tile else {
        return;
    };

    // -28 degree counter-clockwise tilt in image coordinates (reading bottom-left -> top-right)
    let angle = -28.0_f32.to_radians();
    let cos_a = angle.cos();
    let sin_a = angle.sin();

    let tw = tile.width as f32;
    let th = tile.height as f32;
    let half_w = tw * 0.5;
    let half_h = th * 0.5;

    let rot_w = (tw * cos_a.abs() + th * sin_a.abs()).ceil() as i32;
    let rot_h = (tw * sin_a.abs() + th * cos_a.abs()).ceil() as i32;

    let step_x = (rot_w + (px_size * 2.8) as i32).max(260);
    let step_y = (rot_h + (px_size * 3.8) as i32).max(200);

    let wm_gray = 132.0f32;
    let max_alpha = 0.13f32;
    let img_w = rgb.width as i32;
    let img_h = rgb.height as i32;

    let mut row_idx = 0i32;
    let mut cy = step_y / 3;
    while cy < img_h + rot_h {
        let row_shift = if row_idx % 2 == 1 { step_x / 2 } else { 0 };
        let mut cx = -row_shift + step_x / 3;
        while cx < img_w + rot_w {
            let x_start = (cx - rot_w / 2 - 2).max(0);
            let x_end = (cx + rot_w / 2 + 2).min(img_w - 1);
            let y_start = (cy - rot_h / 2 - 2).max(0);
            let y_end = (cy + rot_h / 2 + 2).min(img_h - 1);

            for py in y_start..=y_end {
                let dy = (py - cy) as f32;
                let row_off = (py as usize) * (rgb.width as usize);
                for px in x_start..=x_end {
                    let dx = (px - cx) as f32;
                    // Inverse rotation maps page coordinates back into tile coordinates.
                    let tx = dx * cos_a + dy * sin_a + half_w;
                    let ty = -dx * sin_a + dy * cos_a + half_h;
                    let cov = sample_tile_bilinear(&tile, tx, ty);
                    if cov > 0.02 {
                        let a = (cov * max_alpha).min(max_alpha);
                        let inv_a = 1.0 - a;
                        let off = (row_off + px as usize) * 3;
                        rgb.data[off] = (rgb.data[off] as f32 * inv_a + wm_gray * a) as u8;
                        rgb.data[off + 1] = (rgb.data[off + 1] as f32 * inv_a + wm_gray * a) as u8;
                        rgb.data[off + 2] = (rgb.data[off + 2] as f32 * inv_a + wm_gray * a) as u8;
                    }
                }
            }
            cx += step_x;
        }
        cy += step_y;
        row_idx += 1;
    }
}
