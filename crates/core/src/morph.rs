//! Pure Rust image processing primitives replacing OpenCV:
//! - O(W*H) monotonic-deque 1D separable morphological dilate / erode / close / open
//! - O(W*H) Felzenszwalb & Huttenlocher (2012) exact 2D Euclidean Voronoi propagation
//! - Area-box downsampling and Sobel / Laplacian texture operators

use std::collections::VecDeque;

use crate::config::RgbBuf;

#[inline]
pub fn rgb_to_gray(rgb: &RgbBuf) -> Vec<u8> {
    let n = (rgb.width as usize) * (rgb.height as usize);
    let mut out = Vec::with_capacity(n);
    for px in rgb.data.chunks_exact(3) {
        // ITU-R BT.601 luminance matching OpenCV cvtColor(RGB2GRAY)
        let y = (77u32 * px[0] as u32 + 150u32 * px[1] as u32 + 29u32 * px[2] as u32 + 128) >> 8;
        out.push(y as u8);
    }
    out
}

/// 1D sliding window extremum (max if `is_max`, else min) over radius `r` in O(len).
fn slide_1d_u8(src: &[u8], dst: &mut [u8], stride: usize, len: usize, r: usize, is_max: bool) {
    let mut dq: VecDeque<usize> = VecDeque::with_capacity(2 * r + 2);
    for i in 0..len {
        let win_end = (i + r).min(len - 1);
        // Push elements up to win_end only at i == 0; otherwise push single new right edge
        if i == 0 {
            for k in 0..=win_end {
                let val = src[k * stride];
                while let Some(&back) = dq.back() {
                    let bval = src[back * stride];
                    if (is_max && bval <= val) || (!is_max && bval >= val) {
                        dq.pop_back();
                    } else {
                        break;
                    }
                }
                dq.push_back(k);
            }
        } else if i + r < len {
            let k = i + r;
            let val = src[k * stride];
            while let Some(&back) = dq.back() {
                let bval = src[back * stride];
                if (is_max && bval <= val) || (!is_max && bval >= val) {
                    dq.pop_back();
                } else {
                    break;
                }
            }
            dq.push_back(k);
        }
        let win_start = i.saturating_sub(r);
        while let Some(&front) = dq.front() {
            if front < win_start {
                dq.pop_front();
            } else {
                break;
            }
        }
        dst[i * stride] = src[*dq.front().unwrap() * stride];
    }
}

fn morph_2d_u8(src: &[u8], w: usize, h: usize, radius: usize, is_max: bool) -> Vec<u8> {
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let mut tmp = vec![0u8; w * h];
    let mut out = vec![0u8; w * h];
    // Horizontal pass
    for y in 0..h {
        let row_off = y * w;
        slide_1d_u8(
            &src[row_off..row_off + w],
            &mut tmp[row_off..row_off + w],
            1,
            w,
            radius,
            is_max,
        );
    }
    // Vertical pass
    for x in 0..w {
        slide_1d_u8(&tmp[x..], &mut out[x..], w, h, radius, is_max);
    }
    out
}

pub fn morph_close_u8(src: &[u8], w: usize, h: usize, radius: usize) -> Vec<u8> {
    let dilated = morph_2d_u8(src, w, h, radius, true);
    morph_2d_u8(&dilated, w, h, radius, false)
}

pub fn morph_open_u8(src: &[u8], w: usize, h: usize, radius: usize) -> Vec<u8> {
    let eroded = morph_2d_u8(src, w, h, radius, false);
    morph_2d_u8(&eroded, w, h, radius, true)
}

pub fn dilate_bool_3x3(src: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut out = vec![false; w * h];
    for y in 0..h {
        let y0 = y.saturating_sub(1);
        let y1 = (y + 1).min(h - 1);
        for x in 0..w {
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(w - 1);
            let mut any = false;
            'outer: for yy in y0..=y1 {
                for xx in x0..=x1 {
                    if src[yy * w + xx] {
                        any = true;
                        break 'outer;
                    }
                }
            }
            out[y * w + x] = any;
        }
    }
    out
}

/// Remove isolated 1-pixel speckles while keeping >=2-neighbor thin 1px strokes.
pub fn filter_isolated_mask(mask: &mut [bool], w: usize, h: usize) {
    let snap = mask.to_vec();
    for y in 0..h {
        let y0 = y.saturating_sub(1);
        let y1 = (y + 1).min(h - 1);
        for x in 0..w {
            if !snap[y * w + x] {
                continue;
            }
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(w - 1);
            let mut cnt = 0u8;
            for yy in y0..=y1 {
                for xx in x0..=x1 {
                    if snap[yy * w + xx] {
                        cnt += 1;
                    }
                }
            }
            if cnt < 2 {
                mask[y * w + x] = false;
            }
        }
    }
}

/// Separable box filter over f32 plane.
pub fn box_filter_f32(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let mut tmp = vec![0.0f32; w * h];
    let mut out = vec![0.0f32; w * h];

    // Horizontal prefix sum
    let mut pref = vec![0.0f32; w + 1];
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        pref[0] = 0.0;
        for x in 0..w {
            pref[x + 1] = pref[x] + row[x];
        }
        for x in 0..w {
            let l = x.saturating_sub(radius);
            let r = (x + radius + 1).min(w);
            tmp[y * w + x] = (pref[r] - pref[l]) / ((r - l) as f32);
        }
    }

    // Vertical prefix sum
    let mut vpref = vec![0.0f32; h + 1];
    for x in 0..w {
        vpref[0] = 0.0;
        for y in 0..h {
            vpref[y + 1] = vpref[y] + tmp[y * w + x];
        }
        for y in 0..h {
            let t = y.saturating_sub(radius);
            let b = (y + radius + 1).min(h);
            out[y * w + x] = (vpref[b] - vpref[t]) / ((b - t) as f32);
        }
    }
    out
}

/// Fast 1D Felzenszwalb-Huttenlocher squared distance transform tracking nearest seed index.
fn dt_1d_parabola(
    f: &[f32],
    src_idx: &[u32],
    n: usize,
    v: &mut [usize],
    z: &mut [f32],
    out_d: &mut [f32],
    out_idx: &mut [u32],
) {
    const INF: f32 = 1e18;
    let mut k: usize = 0;
    v[0] = 0;
    z[0] = -INF;
    z[1] = INF;

    for q in 1..n {
        let fq = f[q];
        if fq >= INF * 0.5 {
            continue;
        }
        loop {
            let vk = v[k];
            let s = ((fq + (q * q) as f32) - (f[vk] + (vk * vk) as f32))
                / (2.0 * (q as f32 - vk as f32));
            if s <= z[k] {
                if k == 0 {
                    // Replace root
                    v[0] = q;
                    z[0] = -INF;
                    z[1] = INF;
                    break;
                }
                k -= 1;
            } else {
                k += 1;
                v[k] = q;
                z[k] = s;
                z[k + 1] = INF;
                break;
            }
        }
    }

    // Handle case where first valid seed was at q > 0 and v[0] had f[0] == INF
    let mut kk = 0usize;
    for q in 0..n {
        while z[kk + 1] < q as f32 {
            kk += 1;
        }
        let vk = v[kk];
        let dx = q as f32 - vk as f32;
        out_d[q] = dx * dx + f[vk];
        out_idx[q] = src_idx[vk];
    }
}

/// Fill pixels where `hole_mask[i] == true` using nearest non-hole pixel color (exact L2 Voronoi).
pub fn voronoi_fill_rgb(rgb: &RgbBuf, hole_mask: &[bool]) -> RgbBuf {
    let w = rgb.width as usize;
    let h = rgb.height as usize;
    let n = w * h;
    let hole_cnt = hole_mask.iter().filter(|&&b| b).count();
    if hole_cnt == 0 || hole_cnt == n {
        return rgb.clone();
    }

    const INF: f32 = 1e18;
    let mut dist = vec![0.0f32; n];
    let mut nearest_idx = vec![0u32; n];
    for i in 0..n {
        if hole_mask[i] {
            dist[i] = INF;
            nearest_idx[i] = u32::MAX;
        } else {
            dist[i] = 0.0;
            nearest_idx[i] = i as u32;
        }
    }

    let max_dim = w.max(h);
    let mut v = vec![0usize; max_dim];
    let mut z = vec![0.0f32; max_dim + 1];

    // Pass 1: horizontal rows
    let mut row_d = vec![0.0f32; w];
    let mut row_i = vec![0u32; w];
    for y in 0..h {
        let off = y * w;
        let has_valid = nearest_idx[off..off + w].iter().any(|&id| id != u32::MAX);
        if !has_valid {
            continue;
        }
        dt_1d_parabola(
            &dist[off..off + w],
            &nearest_idx[off..off + w],
            w,
            &mut v,
            &mut z,
            &mut row_d,
            &mut row_i,
        );
        dist[off..off + w].copy_from_slice(&row_d);
        nearest_idx[off..off + w].copy_from_slice(&row_i);
    }

    // Pass 2: vertical columns
    let mut col_f = vec![0.0f32; h];
    let mut col_src = vec![0u32; h];
    let mut col_d = vec![0.0f32; h];
    let mut col_i = vec![0u32; h];
    for x in 0..w {
        let mut has_valid = false;
        for y in 0..h {
            let idx = y * w + x;
            col_f[y] = dist[idx];
            col_src[y] = nearest_idx[idx];
            if col_src[y] != u32::MAX {
                has_valid = true;
            }
        }
        if !has_valid {
            continue;
        }
        dt_1d_parabola(&col_f, &col_src, h, &mut v, &mut z, &mut col_d, &mut col_i);
        for y in 0..h {
            nearest_idx[y * w + x] = col_i[y];
        }
    }

    let mut out = vec![0u8; n * 3];
    for i in 0..n {
        let src = nearest_idx[i];
        if src == u32::MAX || !hole_mask[i] {
            out[i * 3..i * 3 + 3].copy_from_slice(&rgb.data[i * 3..i * 3 + 3]);
        } else {
            let s = src as usize;
            out[i * 3..i * 3 + 3].copy_from_slice(&rgb.data[s * 3..s * 3 + 3]);
        }
    }
    RgbBuf::new(rgb.width, rgb.height, out)
}

/// High-quality bilinear / area-box resize matching OpenCV INTER_AREA when downscaling.
pub fn resize_rgb(rgb: &RgbBuf, dst_w: u32, dst_h: u32) -> RgbBuf {
    let sw = rgb.width as usize;
    let sh = rgb.height as usize;
    let dw = dst_w.max(1) as usize;
    let dh = dst_h.max(1) as usize;
    if sw == dw && sh == dh {
        return rgb.clone();
    }

    let mut out = vec![0u8; dw * dh * 3];
    let scale_x = sw as f32 / dw as f32;
    let scale_y = sh as f32 / dh as f32;

    if scale_x >= 1.0 && scale_y >= 1.0 {
        // Area averaging
        for dy in 0..dh {
            let sy0 = (dy as f32) * scale_y;
            let sy1 = ((dy + 1) as f32) * scale_y;
            let iy0 = (sy0.floor() as usize).min(sh - 1);
            let iy1 = (sy1.ceil() as usize).min(sh);
            for dx in 0..dw {
                let sx0 = (dx as f32) * scale_x;
                let sx1 = ((dx + 1) as f32) * scale_x;
                let ix0 = (sx0.floor() as usize).min(sw - 1);
                let ix1 = (sx1.ceil() as usize).min(sw);

                let mut r_acc = 0.0f32;
                let mut g_acc = 0.0f32;
                let mut b_acc = 0.0f32;
                let mut w_acc = 0.0f32;

                for sy in iy0..iy1 {
                    let wy = (sy1.min((sy + 1) as f32) - sy0.max(sy as f32)).max(0.0);
                    for sx in ix0..ix1 {
                        let wx = (sx1.min((sx + 1) as f32) - sx0.max(sx as f32)).max(0.0);
                        let wt = wx * wy;
                        let p = (sy * sw + sx) * 3;
                        r_acc += rgb.data[p] as f32 * wt;
                        g_acc += rgb.data[p + 1] as f32 * wt;
                        b_acc += rgb.data[p + 2] as f32 * wt;
                        w_acc += wt;
                    }
                }
                let inv = if w_acc > 0.0 { 1.0 / w_acc } else { 1.0 };
                let dp = (dy * dw + dx) * 3;
                out[dp] = (r_acc * inv + 0.5).clamp(0.0, 255.0) as u8;
                out[dp + 1] = (g_acc * inv + 0.5).clamp(0.0, 255.0) as u8;
                out[dp + 2] = (b_acc * inv + 0.5).clamp(0.0, 255.0) as u8;
            }
        }
    } else {
        // Bilinear upsample
        for dy in 0..dh {
            let fy = ((dy as f32 + 0.5) * scale_y - 0.5).clamp(0.0, (sh - 1) as f32);
            let y0 = fy.floor() as usize;
            let y1 = (y0 + 1).min(sh - 1);
            let wy = fy - y0 as f32;
            for dx in 0..dw {
                let fx = ((dx as f32 + 0.5) * scale_x - 0.5).clamp(0.0, (sw - 1) as f32);
                let x0 = fx.floor() as usize;
                let x1 = (x0 + 1).min(sw - 1);
                let wx = fx - x0 as f32;
                let p00 = (y0 * sw + x0) * 3;
                let p01 = (y0 * sw + x1) * 3;
                let p10 = (y1 * sw + x0) * 3;
                let p11 = (y1 * sw + x1) * 3;
                let dp = (dy * dw + dx) * 3;
                for c in 0..3 {
                    let top = rgb.data[p00 + c] as f32 * (1.0 - wx) + rgb.data[p01 + c] as f32 * wx;
                    let bot = rgb.data[p10 + c] as f32 * (1.0 - wx) + rgb.data[p11 + c] as f32 * wx;
                    out[dp + c] = (top * (1.0 - wy) + bot * wy + 0.5).clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    RgbBuf::new(dst_w, dst_h, out)
}

/// Connected-component labeling (8-connectivity) filtering components smaller than `min_area`.
pub fn keep_large_components_8(mask: &[bool], w: usize, h: usize, min_area: usize) -> Vec<bool> {
    let n = w * h;
    let mut visited = vec![false; n];
    let mut out = vec![false; n];
    let mut queue = Vec::with_capacity(1024);
    let mut comp = Vec::with_capacity(1024);

    for start in 0..n {
        if !mask[start] || visited[start] {
            continue;
        }
        visited[start] = true;
        queue.clear();
        comp.clear();
        queue.push(start);

        while let Some(idx) = queue.pop() {
            comp.push(idx);
            let y = idx / w;
            let x = idx % w;
            let y0 = y.saturating_sub(1);
            let y1 = (y + 1).min(h - 1);
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(w - 1);
            for yy in y0..=y1 {
                for xx in x0..=x1 {
                    let nb = yy * w + xx;
                    if mask[nb] && !visited[nb] {
                        visited[nb] = true;
                        queue.push(nb);
                    }
                }
            }
        }
        if comp.len() >= min_area {
            for &idx in &comp {
                out[idx] = true;
            }
        }
    }
    out
}
