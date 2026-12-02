//! Discrete Wavelet Transform for JPEG 2000
//!
//! Implements both the 5/3 reversible (Le Gall) transform for lossless coding
//! and the 9/7 irreversible (CDF 9/7) transform for lossy coding.

use crate::tcd::{resolution_rect, Rect};

// ---------------------------------------------------------------------------
// 5/3 Reversible (Le Gall) — integer, lossless
// ---------------------------------------------------------------------------

/// Mirror-extend index into range [0, len).
#[inline]
fn mirror(i: isize, len: usize) -> usize {
    if len == 1 {
        return 0;
    }
    let period = 2 * (len as isize - 1);
    let m = i.rem_euclid(period);
    m.min(period - m) as usize
}

#[inline]
fn even_count(n: usize, i0: u32) -> usize {
    (n + 1 - (i0 & 1) as usize) / 2
}

fn interleave(data: &[i32], i0: u32) -> Vec<i64> {
    let n = data.len();
    let odd = (i0 & 1) as usize;
    let n_low = even_count(n, i0);
    let mut out = vec![0i64; n];
    for (k, &v) in data[..n_low].iter().enumerate() {
        out[2 * k + odd] = i64::from(v);
    }
    for (k, &v) in data[n_low..].iter().enumerate() {
        out[2 * k + 1 - odd] = i64::from(v);
    }
    out
}

/// 1D forward 5/3 DWT (T.800 F.4.6 and F.4.8.1) of the samples with absolute
/// indices `i0 .. i0 + data.len()`. The result is packed as `[low | high]`:
/// the samples at even absolute indices first, then those at odd ones.
pub fn dwt53_forward_1d_at(data: &mut [i32], i0: u32) {
    let n = data.len();
    if n == 0 {
        return;
    }
    let odd = (i0 & 1) as usize;
    if n == 1 {
        if odd == 1 {
            data[0] = data[0].wrapping_mul(2);
        }
        return;
    }

    let x: Vec<i64> = data.iter().map(|&v| i64::from(v)).collect();
    let xe = |p: isize| x[mirror(p, n)];
    let is_even = |p: isize| (p + odd as isize) % 2 == 0;

    let mut y = vec![0i64; n + 4];
    let at = |p: isize| (p + 2) as usize;
    for p in -2..(n as isize + 2) {
        if !is_even(p) {
            y[at(p)] = xe(p) - ((xe(p - 1) + xe(p + 1)) >> 1);
        }
    }
    for p in 0..n as isize {
        if is_even(p) {
            y[at(p)] = xe(p) + ((y[at(p - 1)] + y[at(p + 1)] + 2) >> 2);
        }
    }

    let n_low = even_count(n, i0);
    for k in 0..n_low {
        data[k] = y[at((2 * k + odd) as isize)] as i32;
    }
    for k in 0..n - n_low {
        data[n_low + k] = y[at((2 * k + 1 - odd) as isize)] as i32;
    }
}

/// 1D inverse 5/3 DWT (T.800 F.3.6 to F.3.8.1) of the samples with absolute
/// indices `i0 .. i0 + data.len()`, given packed as `[low | high]`. The
/// result is in absolute-index order.
pub fn dwt53_inverse_1d_at(data: &mut [i32], i0: u32) {
    let n = data.len();
    if n == 0 {
        return;
    }
    let odd = (i0 & 1) as usize;
    if n == 1 {
        if odd == 1 {
            data[0] /= 2;
        }
        return;
    }

    let y = interleave(data, i0);
    let ye = |p: isize| y[mirror(p, n)];
    let is_even = |p: isize| (p + odd as isize) % 2 == 0;

    let mut x = vec![0i64; n + 2];
    let at = |p: isize| (p + 1) as usize;
    for p in -1..=(n as isize) {
        if is_even(p) {
            x[at(p)] = ye(p) - ((ye(p - 1) + ye(p + 1) + 2) >> 2);
        }
    }
    for p in 0..n as isize {
        if !is_even(p) {
            x[at(p)] = ye(p) + ((x[at(p - 1)] + x[at(p + 1)]) >> 1);
        }
    }

    for (p, d) in data.iter_mut().enumerate() {
        *d = x[p + 1] as i32;
    }
}

/// 1D forward 5/3 DWT of a signal starting at an even absolute index.
///
/// Input:  `data[0..N]` — the signal.
/// Output: `data[0..half_len]` = low (L), `data[half_len..N]` = high (H), in-place.
pub fn dwt53_forward_1d(data: &mut [i32]) {
    dwt53_forward_1d_at(data, 0);
}

/// 1D inverse 5/3 DWT of a signal starting at an even absolute index.
///
/// Input:  `data[0..half_len]` = low, `data[half_len..N]` = high.
/// Output: `data[0..N]` — reconstructed signal, in-place.
pub fn dwt53_inverse_1d(data: &mut [i32]) {
    dwt53_inverse_1d_at(data, 0);
}

fn transform_rows(data: &mut [i32], stride: usize, rect: Rect, f: fn(&mut [i32], u32)) {
    let w = (rect.x1 - rect.x0) as usize;
    for row in 0..(rect.y1 - rect.y0) as usize {
        f(&mut data[row * stride..row * stride + w], rect.x0);
    }
}

fn transform_columns(data: &mut [i32], stride: usize, rect: Rect, f: fn(&mut [i32], u32)) {
    let h = (rect.y1 - rect.y0) as usize;
    let mut col = vec![0i32; h];
    for c in 0..(rect.x1 - rect.x0) as usize {
        for (r, v) in col.iter_mut().enumerate() {
            *v = data[r * stride + c];
        }
        f(&mut col, rect.y0);
        for (r, v) in col.iter().enumerate() {
            data[r * stride + c] = *v;
        }
    }
}

/// 2D forward 5/3 DWT (T.800 F.4.1 to F.4.5) of a tile-component spanning
/// `x0..x1` × `y0..y1` on its own sample grid, stored row-major with stride
/// `x1 - x0`, over `levels` decomposition levels.
///
/// Each level transforms columns, then rows, of the current resolution, and
/// leaves its LL band top-left, HL to its right, LH below it and HH in the
/// remaining corner, sized by the coordinate rules of T.800 B.5.
pub fn dwt53_forward_2d_at(data: &mut [i32], rect: Rect, levels: u32) {
    let stride = (rect.x1 - rect.x0) as usize;
    for k in 0..levels {
        let r = resolution_rect(rect, levels, levels - k);
        transform_columns(data, stride, r, dwt53_forward_1d_at);
        transform_rows(data, stride, r, dwt53_forward_1d_at);
    }
}

/// 2D inverse 5/3 DWT (T.800 F.3.1 to F.3.5): the inverse of
/// [`dwt53_forward_2d_at`]. Each level runs HOR_SR over the rows, then
/// VER_SR over the columns, of the next finer resolution.
pub fn dwt53_inverse_2d_at(data: &mut [i32], rect: Rect, levels: u32) {
    let stride = (rect.x1 - rect.x0) as usize;
    for k in (0..levels).rev() {
        let r = resolution_rect(rect, levels, levels - k);
        transform_rows(data, stride, r, dwt53_inverse_1d_at);
        transform_columns(data, stride, r, dwt53_inverse_1d_at);
    }
}

/// 2D forward 5/3 DWT of a `width` × `height` component whose origin is (0, 0).
pub fn dwt53_forward_2d(data: &mut [i32], width: usize, height: usize, levels: usize) {
    dwt53_forward_2d_at(data, origin_rect(width, height), levels as u32);
}

/// 2D inverse 5/3 DWT of a `width` × `height` component whose origin is (0, 0).
pub fn dwt53_inverse_2d(data: &mut [i32], width: usize, height: usize, levels: usize) {
    dwt53_inverse_2d_at(data, origin_rect(width, height), levels as u32);
}

fn origin_rect(width: usize, height: usize) -> Rect {
    Rect {
        x0: 0,
        y0: 0,
        x1: width as u32,
        y1: height as u32,
    }
}

// ---------------------------------------------------------------------------
// 9/7 Irreversible (CDF 9/7) — float
// ---------------------------------------------------------------------------

const ALPHA: f64 = -1.586134342;
const BETA: f64 = -0.052980118;
const GAMMA: f64 = 0.882911075;
const DELTA: f64 = 0.443506852;
const K: f64 = 1.230174105;
const INV_K: f64 = 1.0 / 1.230174105;

/// Mirror-extend for f64 arrays.
#[inline]
fn mirror_f(i: isize, len: usize) -> usize {
    mirror(i, len)
}

/// 1D forward 9/7 DWT (analysis).
pub fn dwt97_forward_1d(data: &mut [f64]) {
    let n = data.len();
    if n <= 1 {
        return;
    }

    let n_low = (n + 1) / 2;
    let n_high = n / 2;

    let src = data.to_vec();
    let mut low: Vec<f64> = (0..n_low).map(|i| src[2 * i]).collect();
    let mut high: Vec<f64> = (0..n_high).map(|i| src[2 * i + 1]).collect();

    // Step 1: ALPHA predict
    for i in 0..n_high {
        let left = low[i];
        let right = low[mirror_f(i as isize + 1, n_low)];
        high[i] += ALPHA * (left + right);
    }

    // Step 2: BETA update
    for i in 0..n_low {
        let left = high[mirror_f(i as isize - 1, n_high.max(1))];
        let right = high[mirror_f(i as isize, n_high.max(1))];
        low[i] += BETA * (left + right);
    }

    // Step 3: GAMMA predict
    for i in 0..n_high {
        let left = low[i];
        let right = low[mirror_f(i as isize + 1, n_low)];
        high[i] += GAMMA * (left + right);
    }

    // Step 4: DELTA update
    for i in 0..n_low {
        let left = high[mirror_f(i as isize - 1, n_high.max(1))];
        let right = high[mirror_f(i as isize, n_high.max(1))];
        low[i] += DELTA * (left + right);
    }

    // Scale
    for v in low.iter_mut() {
        *v *= INV_K;
    }
    for v in high.iter_mut() {
        *v *= K;
    }

    data[..n_low].copy_from_slice(&low);
    data[n_low..].copy_from_slice(&high);
}

/// 1D inverse 9/7 DWT (synthesis).
pub fn dwt97_inverse_1d(data: &mut [f64]) {
    let n = data.len();
    if n <= 1 {
        return;
    }

    let n_low = (n + 1) / 2;
    let n_high = n / 2;

    let mut low = data[..n_low].to_vec();
    let mut high = data[n_low..].to_vec();

    // Undo scale
    for v in low.iter_mut() {
        *v *= K;
    }
    for v in high.iter_mut() {
        *v *= INV_K;
    }

    // Undo step 4: DELTA update
    for i in 0..n_low {
        let left = high[mirror_f(i as isize - 1, n_high.max(1))];
        let right = high[mirror_f(i as isize, n_high.max(1))];
        low[i] -= DELTA * (left + right);
    }

    // Undo step 3: GAMMA predict
    for i in 0..n_high {
        let left = low[i];
        let right = low[mirror_f(i as isize + 1, n_low)];
        high[i] -= GAMMA * (left + right);
    }

    // Undo step 2: BETA update
    for i in 0..n_low {
        let left = high[mirror_f(i as isize - 1, n_high.max(1))];
        let right = high[mirror_f(i as isize, n_high.max(1))];
        low[i] -= BETA * (left + right);
    }

    // Undo step 1: ALPHA predict
    for i in 0..n_high {
        let left = low[i];
        let right = low[mirror_f(i as isize + 1, n_low)];
        high[i] -= ALPHA * (left + right);
    }

    // Interleave
    for i in 0..n_low {
        data[2 * i] = low[i];
    }
    for i in 0..n_high {
        data[2 * i + 1] = high[i];
    }
}

/// 2D forward 9/7 DWT with multi-level support.
pub fn dwt97_forward_2d(data: &mut [f64], width: usize, height: usize, levels: usize) {
    let mut w = width;
    let mut h = height;
    for _ in 0..levels {
        if w <= 1 && h <= 1 {
            break;
        }
        // Rows
        for row in 0..h {
            let mut row_buf: Vec<f64> = (0..w).map(|c| data[row * width + c]).collect();
            dwt97_forward_1d(&mut row_buf);
            for c in 0..w {
                data[row * width + c] = row_buf[c];
            }
        }
        // Columns
        for col in 0..w {
            let mut col_buf: Vec<f64> = (0..h).map(|r| data[r * width + col]).collect();
            dwt97_forward_1d(&mut col_buf);
            for r in 0..h {
                data[r * width + col] = col_buf[r];
            }
        }
        w = (w + 1) / 2;
        h = (h + 1) / 2;
    }
}

/// 2D inverse 9/7 DWT with multi-level support.
pub fn dwt97_inverse_2d(data: &mut [f64], width: usize, height: usize, levels: usize) {
    let mut sizes: Vec<(usize, usize)> = Vec::new();
    let mut w = width;
    let mut h = height;
    for _ in 0..levels {
        if w <= 1 && h <= 1 {
            break;
        }
        sizes.push((w, h));
        w = (w + 1) / 2;
        h = (h + 1) / 2;
    }

    for &(w, h) in sizes.iter().rev() {
        // Columns
        for col in 0..w {
            let mut col_buf: Vec<f64> = (0..h).map(|r| data[r * width + col]).collect();
            dwt97_inverse_1d(&mut col_buf);
            for r in 0..h {
                data[r * width + col] = col_buf[r];
            }
        }
        // Rows
        for row in 0..h {
            let mut row_buf: Vec<f64> = (0..w).map(|c| data[row * width + c]).collect();
            dwt97_inverse_1d(&mut row_buf);
            for c in 0..w {
                data[row * width + c] = row_buf[c];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirror_basic() {
        assert_eq!(mirror(-1, 4), 1);
        assert_eq!(mirror(4, 4), 2);
        assert_eq!(mirror(0, 1), 0);
        assert_eq!(mirror(3, 4), 3);
    }

    #[test]
    fn dwt53_roundtrip_simple() {
        let original = vec![1, 2, 3, 4, 5, 6, 7, 8];
        let mut data = original.clone();
        dwt53_forward_1d(&mut data);
        dwt53_inverse_1d(&mut data);
        assert_eq!(data, original);
    }
}
