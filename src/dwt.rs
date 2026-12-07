//! Discrete Wavelet Transform for JPEG 2000
//!
//! Implements both the 5/3 reversible (Le Gall) transform for lossless coding
//! and the 9/7 irreversible (CDF 9/7) transform for lossy coding.

use crate::budget::Budget;
use crate::error::Result;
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

fn interleave<T: Copy, U: From<T>>(data: &[T], i0: u32, out: &mut [U]) {
    let n = data.len();
    let odd = (i0 & 1) as usize;
    let n_low = even_count(n, i0);
    for (k, &v) in data[..n_low].iter().enumerate() {
        out[2 * k + odd] = U::from(v);
    }
    for (k, &v) in data[n_low..].iter().enumerate() {
        out[2 * k + 1 - odd] = U::from(v);
    }
}

fn deinterleave<U, T>(y: impl Fn(usize) -> U, i0: u32, data: &mut [T], f: impl Fn(U) -> T) {
    let n = data.len();
    let odd = (i0 & 1) as usize;
    let (low, high) = data.split_at_mut(even_count(n, i0));
    for (k, d) in low.iter_mut().enumerate() {
        *d = f(y(2 * k + odd));
    }
    for (k, d) in high.iter_mut().enumerate() {
        *d = f(y(2 * k + 1 - odd));
    }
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
    let is_even = |p: isize| is_even_at(p, odd);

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

    deinterleave(|p| y[at(p as isize)], i0, data, |v| v as i32);
}

/// 1D inverse 5/3 DWT (T.800 F.3.6 to F.3.8.1) of the samples with absolute
/// indices `i0 .. i0 + data.len()`, given packed as `[low | high]`. The
/// result is in absolute-index order.
pub fn dwt53_inverse_1d_at(data: &mut [i32], i0: u32) {
    inverse_1d_at(data, i0);
}

fn dwt53_inverse_line(data: &mut [i32], i0: u32, y: &mut [i64], x: &mut [i64]) {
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

    let y = &mut y[..n];
    interleave(data, i0, y);
    let ye = |p: isize| y[mirror(p, n)];
    let is_even = |p: isize| is_even_at(p, odd);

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

fn transform_rows<T>(data: &mut [T], stride: usize, rect: Rect, mut f: impl FnMut(&mut [T], u32)) {
    let w = (rect.x1 - rect.x0) as usize;
    for row in 0..(rect.y1 - rect.y0) as usize {
        f(&mut data[row * stride..row * stride + w], rect.x0);
    }
}

fn transform_columns<T: Copy>(
    data: &mut [T],
    stride: usize,
    rect: Rect,
    col: &mut [T],
    mut f: impl FnMut(&mut [T], u32),
) {
    let col = &mut col[..(rect.y1 - rect.y0) as usize];
    for c in 0..(rect.x1 - rect.x0) as usize {
        for (r, v) in col.iter_mut().enumerate() {
            *v = data[r * stride + c];
        }
        f(col, rect.y0);
        for (r, v) in col.iter().enumerate() {
            data[r * stride + c] = *v;
        }
    }
}

fn forward_2d_at<T: Copy + Default>(data: &mut [T], rect: Rect, levels: u32, f: fn(&mut [T], u32)) {
    let stride = (rect.x1 - rect.x0) as usize;
    let mut col = vec![T::default(); (rect.y1 - rect.y0) as usize];
    for k in 0..levels {
        let r = resolution_rect(rect, levels, levels - k);
        transform_columns(data, stride, r, &mut col, f);
        transform_rows(data, stride, r, f);
    }
}

/// A sample type the inverse transform runs on: `i32` for the 5/3, `f64`
/// for the 9/7.
pub trait InverseSample: Copy + Default {
    /// The type the lifting steps compute in.
    type Wide: Copy + Default;
    /// How many samples the extended signal has beyond the line's own.
    const EXTENSION: u64;
    /// The 1D inverse of `data`, at absolute index `i0`, computing in `y`
    /// and `x`, which hold at least the line's length and the extended
    /// length.
    fn inverse_line(data: &mut [Self], i0: u32, y: &mut [Self::Wide], x: &mut [Self::Wide]);
}

impl InverseSample for i32 {
    type Wide = i64;
    const EXTENSION: u64 = 2;
    fn inverse_line(data: &mut [i32], i0: u32, y: &mut [i64], x: &mut [i64]) {
        dwt53_inverse_line(data, i0, y, x);
    }
}

impl InverseSample for f64 {
    type Wide = f64;
    const EXTENSION: u64 = 2 * EXT_97 as u64;
    fn inverse_line(data: &mut [f64], i0: u32, y: &mut [f64], x: &mut [f64]) {
        dwt97_inverse_line(data, i0, y, x);
    }
}

/// The working buffers of a 2D inverse transform: one column of the
/// tile-component, and the interleaved and the extended copy of its longest
/// row or column. A transform of no levels needs none.
pub struct InverseScratch<T: InverseSample> {
    col: Vec<T>,
    y: Vec<T::Wide>,
    x: Vec<T::Wide>,
}

impl<T: InverseSample> InverseScratch<T> {
    fn lengths(rect: Rect, levels: u32) -> (u64, u64, u64) {
        if levels == 0 {
            return (0, 0, 0);
        }
        let h = u64::from(rect.y1 - rect.y0);
        let n = u64::from(rect.x1 - rect.x0).max(h);
        (h, n, n + T::EXTENSION)
    }

    /// The buffers for `levels` levels of a tile-component spanning `rect`.
    pub fn new(rect: Rect, levels: u32) -> Self {
        let (h, n, extended) = Self::lengths(rect, levels);
        Self {
            col: vec![T::default(); h as usize],
            y: vec![T::Wide::default(); n as usize],
            x: vec![T::Wide::default(); extended as usize],
        }
    }

    /// [`InverseScratch::new`], charged to `budget` before it is allocated.
    ///
    /// # Errors
    /// `Jp2Error::LimitExceeded` when the buffers would pass the limit.
    pub fn charged(rect: Rect, levels: u32, budget: &mut Budget) -> Result<Self> {
        let (h, n, extended) = Self::lengths(rect, levels);
        budget.charge::<T>(h)?;
        budget.charge::<T::Wide>(n)?;
        budget.charge::<T::Wide>(extended)?;
        Ok(Self::new(rect, levels))
    }
}

fn inverse_1d_at<T: InverseSample>(data: &mut [T], i0: u32) {
    let n = data.len() as u64;
    let mut y = vec![T::Wide::default(); n as usize];
    let mut x = vec![T::Wide::default(); (n + T::EXTENSION) as usize];
    T::inverse_line(data, i0, &mut y, &mut x);
}

fn inverse_2d_at<T: InverseSample>(
    data: &mut [T],
    rect: Rect,
    levels: u32,
    scratch: &mut InverseScratch<T>,
) {
    let stride = (rect.x1 - rect.x0) as usize;
    let InverseScratch { col, y, x } = scratch;
    for k in (0..levels).rev() {
        let r = resolution_rect(rect, levels, levels - k);
        transform_rows(data, stride, r, |line, i0| T::inverse_line(line, i0, y, x));
        transform_columns(data, stride, r, col, |line, i0| {
            T::inverse_line(line, i0, y, x)
        });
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
    forward_2d_at(data, rect, levels, dwt53_forward_1d_at);
}

/// 2D inverse 5/3 DWT (T.800 F.3.1 to F.3.5): the inverse of
/// [`dwt53_forward_2d_at`]. Each level runs HOR_SR over the rows, then
/// VER_SR over the columns, of the next finer resolution, working in
/// `scratch`, made for `rect` and `levels`.
pub fn dwt53_inverse_2d_at(
    data: &mut [i32],
    rect: Rect,
    levels: u32,
    scratch: &mut InverseScratch<i32>,
) {
    inverse_2d_at(data, rect, levels, scratch);
}

/// 2D forward 5/3 DWT of a `width` × `height` component whose origin is (0, 0).
pub fn dwt53_forward_2d(data: &mut [i32], width: usize, height: usize, levels: usize) {
    dwt53_forward_2d_at(data, origin_rect(width, height), levels as u32);
}

/// 2D inverse 5/3 DWT of a `width` × `height` component whose origin is (0, 0).
pub fn dwt53_inverse_2d(data: &mut [i32], width: usize, height: usize, levels: usize) {
    let rect = origin_rect(width, height);
    let levels = levels as u32;
    dwt53_inverse_2d_at(data, rect, levels, &mut InverseScratch::new(rect, levels));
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

const ALPHA: f64 = -1.586_134_342_059_924;
const BETA: f64 = -0.052_980_118_572_961;
const GAMMA: f64 = 0.882_911_075_530_934;
const DELTA: f64 = 0.443_506_852_043_971;
const K: f64 = 1.230_174_104_914_001;

const EXT_97: isize = 4;

fn is_even_at(p: isize, odd: usize) -> bool {
    (p + odd as isize).rem_euclid(2) == 0
}

fn lift(x: &mut [f64], from: isize, to: isize, even: bool, odd: usize, c: f64) {
    let at = |p: isize| (p + EXT_97) as usize;
    for p in from..to {
        if is_even_at(p, odd) == even {
            x[at(p)] += c * (x[at(p - 1)] + x[at(p + 1)]);
        }
    }
}

/// 1D forward 9/7 DWT (T.800 F.4.6 and F.4.8.2) of the samples with absolute
/// indices `i0 .. i0 + data.len()`. The result is packed as `[low | high]`:
/// the samples at even absolute indices first, then those at odd ones.
pub fn dwt97_forward_1d_at(data: &mut [f64], i0: u32) {
    let n = data.len();
    if n == 0 {
        return;
    }
    let odd = (i0 & 1) as usize;
    if n == 1 {
        if odd == 1 {
            data[0] *= 2.0;
        }
        return;
    }

    let ni = n as isize;
    let at = |p: isize| (p + EXT_97) as usize;
    let mut y: Vec<f64> = (-EXT_97..ni + EXT_97).map(|p| data[mirror(p, n)]).collect();
    lift(&mut y, -3, ni + 3, false, odd, ALPHA);
    lift(&mut y, -2, ni + 2, true, odd, BETA);
    lift(&mut y, -1, ni + 1, false, odd, GAMMA);
    lift(&mut y, 0, ni, true, odd, DELTA);
    deinterleave(
        |p| {
            let p = p as isize;
            if is_even_at(p, odd) {
                y[at(p)] / K
            } else {
                K * y[at(p)]
            }
        },
        i0,
        data,
        |v| v,
    );
}

/// 1D inverse 9/7 DWT (T.800 F.3.6 to F.3.8.2) of the samples with absolute
/// indices `i0 .. i0 + data.len()`, given packed as `[low | high]`. The
/// result is in absolute-index order.
pub fn dwt97_inverse_1d_at(data: &mut [f64], i0: u32) {
    inverse_1d_at(data, i0);
}

fn dwt97_inverse_line(data: &mut [f64], i0: u32, y: &mut [f64], x: &mut [f64]) {
    let n = data.len();
    if n == 0 {
        return;
    }
    let odd = (i0 & 1) as usize;
    if n == 1 {
        if odd == 1 {
            data[0] /= 2.0;
        }
        return;
    }

    let ni = n as isize;
    let y = &mut y[..n];
    interleave(data, i0, y);
    let x = &mut x[..n + 2 * EXT_97 as usize];
    for (p, v) in (-EXT_97..ni + EXT_97).zip(x.iter_mut()) {
        let s = y[mirror(p, n)];
        *v = if is_even_at(p, odd) { K * s } else { s / K };
    }
    lift(x, -3, ni + 3, true, odd, -DELTA);
    lift(x, -2, ni + 2, false, odd, -GAMMA);
    lift(x, -1, ni + 1, true, odd, -BETA);
    lift(x, 0, ni, false, odd, -ALPHA);
    data.copy_from_slice(&x[EXT_97 as usize..EXT_97 as usize + n]);
}

/// 1D forward 9/7 DWT of a signal starting at an even absolute index.
pub fn dwt97_forward_1d(data: &mut [f64]) {
    dwt97_forward_1d_at(data, 0);
}

/// 1D inverse 9/7 DWT of a signal starting at an even absolute index.
pub fn dwt97_inverse_1d(data: &mut [f64]) {
    dwt97_inverse_1d_at(data, 0);
}

/// 2D forward 9/7 DWT (T.800 F.4.1 to F.4.5) of a tile-component, laid out
/// as for [`dwt53_forward_2d_at`].
pub fn dwt97_forward_2d_at(data: &mut [f64], rect: Rect, levels: u32) {
    forward_2d_at(data, rect, levels, dwt97_forward_1d_at);
}

/// 2D inverse 9/7 DWT (T.800 F.3.1 to F.3.5): the inverse of
/// [`dwt97_forward_2d_at`]. Each level runs HOR_SR over the rows, then
/// VER_SR over the columns, of the next finer resolution, working in
/// `scratch`, made for `rect` and `levels`.
pub fn dwt97_inverse_2d_at(
    data: &mut [f64],
    rect: Rect,
    levels: u32,
    scratch: &mut InverseScratch<f64>,
) {
    inverse_2d_at(data, rect, levels, scratch);
}

/// 2D forward 9/7 DWT of a `width` × `height` component whose origin is (0, 0).
pub fn dwt97_forward_2d(data: &mut [f64], width: usize, height: usize, levels: usize) {
    dwt97_forward_2d_at(data, origin_rect(width, height), levels as u32);
}

/// 2D inverse 9/7 DWT of a `width` × `height` component whose origin is (0, 0).
pub fn dwt97_inverse_2d(data: &mut [f64], width: usize, height: usize, levels: usize) {
    let rect = origin_rect(width, height);
    let levels = levels as u32;
    dwt97_inverse_2d_at(data, rect, levels, &mut InverseScratch::new(rect, levels));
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
