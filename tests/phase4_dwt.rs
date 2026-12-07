use justjp2::dwt::*;
use justjp2::tcd::{resolution_rect, Rect};

// ---------------------------------------------------------------------------
// 1D 5/3 tests
// ---------------------------------------------------------------------------

#[test]
fn dwt53_encode_decode_4() {
    let original = vec![10, 20, 30, 40];
    let mut data = original.clone();
    dwt53_forward_1d(&mut data);
    // Verify it's actually transformed
    assert_ne!(data, original);
    dwt53_inverse_1d(&mut data);
    assert_eq!(data, original);
}

#[test]
fn dwt53_encode_decode_8() {
    let original = vec![1, 4, 9, 16, 25, 36, 49, 64];
    let mut data = original.clone();
    dwt53_forward_1d(&mut data);
    assert_ne!(data, original);
    dwt53_inverse_1d(&mut data);
    assert_eq!(data, original);
}

#[test]
fn dwt53_encode_decode_odd() {
    let original = vec![5, 10, 15, 20, 25];
    let mut data = original.clone();
    dwt53_forward_1d(&mut data);
    dwt53_inverse_1d(&mut data);
    assert_eq!(data, original);
}

#[test]
fn dwt53_single_sample() {
    let mut data = vec![42];
    dwt53_forward_1d(&mut data);
    assert_eq!(data, vec![42]);
    dwt53_inverse_1d(&mut data);
    assert_eq!(data, vec![42]);
}

#[test]
fn dwt53_two_samples() {
    let original = vec![100, 200];
    let mut data = original.clone();
    dwt53_forward_1d(&mut data);
    dwt53_inverse_1d(&mut data);
    assert_eq!(data, original);
}

// ---------------------------------------------------------------------------
// 1D 9/7 tests
// ---------------------------------------------------------------------------

#[test]
fn dwt97_encode_decode_8() {
    let original: Vec<f64> = vec![1.0, 4.0, 9.0, 16.0, 25.0, 36.0, 49.0, 64.0];
    let mut data = original.clone();
    dwt97_forward_1d(&mut data);
    dwt97_inverse_1d(&mut data);
    for (a, b) in data.iter().zip(original.iter()) {
        assert!((a - b).abs() < 1e-10, "mismatch: got {a}, expected {b}");
    }
}

#[test]
fn dwt97_encode_decode_odd() {
    let original: Vec<f64> = vec![5.0, 10.0, 15.0, 20.0, 25.0];
    let mut data = original.clone();
    dwt97_forward_1d(&mut data);
    dwt97_inverse_1d(&mut data);
    for (a, b) in data.iter().zip(original.iter()) {
        assert!((a - b).abs() < 1e-10, "mismatch: got {a}, expected {b}");
    }
}

#[test]
fn dwt97_precision() {
    // Verify forward+inverse error is extremely small
    let original: Vec<f64> = (0..16).map(|i| (i as f64) * 3.7 + 0.5).collect();
    let mut data = original.clone();
    dwt97_forward_1d(&mut data);
    dwt97_inverse_1d(&mut data);
    let max_err: f64 = data
        .iter()
        .zip(original.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f64, f64::max);
    assert!(max_err < 1e-6, "max error {max_err} exceeds 1e-6");
}

// ---------------------------------------------------------------------------
// 2D 5/3 tests
// ---------------------------------------------------------------------------

#[test]
fn dwt53_2d_4x4_roundtrip() {
    let original: Vec<i32> = (1..=16).collect();
    let mut data = original.clone();
    dwt53_forward_2d(&mut data, 4, 4, 1);
    assert_ne!(data, original);
    dwt53_inverse_2d(&mut data, 4, 4, 1);
    assert_eq!(data, original);
}

#[test]
fn dwt53_2d_8x8_roundtrip() {
    let original: Vec<i32> = (0..64).map(|i| i * 3 + 7).collect();
    let mut data = original.clone();
    dwt53_forward_2d(&mut data, 8, 8, 1);
    dwt53_inverse_2d(&mut data, 8, 8, 1);
    assert_eq!(data, original);
}

#[test]
fn dwt53_2d_non_square() {
    // 8 columns x 4 rows
    let original: Vec<i32> = (0..32).map(|i| i * 5 - 10).collect();
    let mut data = original.clone();
    dwt53_forward_2d(&mut data, 8, 4, 1);
    dwt53_inverse_2d(&mut data, 8, 4, 1);
    assert_eq!(data, original);
}

#[test]
fn dwt53_2d_multi_level() {
    // 8x8 with 3 levels of decomposition
    let original: Vec<i32> = (0..64).map(|i| (i * 7 + 3) % 256).collect();
    let mut data = original.clone();
    dwt53_forward_2d(&mut data, 8, 8, 3);
    dwt53_inverse_2d(&mut data, 8, 8, 3);
    assert_eq!(data, original);
}

#[test]
fn dwt53_2d_single_level() {
    let original: Vec<i32> = (0..16).collect();
    let mut data = original.clone();
    dwt53_forward_2d(&mut data, 4, 4, 1);
    dwt53_inverse_2d(&mut data, 4, 4, 1);
    assert_eq!(data, original);
}

// ---------------------------------------------------------------------------
// 2D 9/7 tests
// ---------------------------------------------------------------------------

#[test]
fn dwt97_2d_8x8_roundtrip() {
    let original: Vec<f64> = (0..64).map(|i| i as f64 * 2.5).collect();
    let mut data = original.clone();
    dwt97_forward_2d(&mut data, 8, 8, 1);
    dwt97_inverse_2d(&mut data, 8, 8, 1);
    let max_err: f64 = data
        .iter()
        .zip(original.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f64, f64::max);
    assert!(max_err < 1e-8, "max error {max_err} exceeds 1e-8");
}

#[test]
fn dwt97_2d_multi_level() {
    let original: Vec<f64> = (0..64).map(|i| i as f64 * 1.3 + 0.7).collect();
    let mut data = original.clone();
    dwt97_forward_2d(&mut data, 8, 8, 3);
    dwt97_inverse_2d(&mut data, 8, 8, 3);
    let max_err: f64 = data
        .iter()
        .zip(original.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f64, f64::max);
    assert!(max_err < 1e-6, "max error {max_err} exceeds 1e-6");
}

// ---------------------------------------------------------------------------
// Additional edge cases for lossless guarantee
// ---------------------------------------------------------------------------

#[test]
fn dwt53_roundtrip_all_zeros() {
    let original = vec![0i32; 16];
    let mut data = original.clone();
    dwt53_forward_1d(&mut data);
    dwt53_inverse_1d(&mut data);
    assert_eq!(data, original);
}

#[test]
fn dwt53_roundtrip_negative_values() {
    let original = vec![-100, 50, -25, 75, -10, 30, -60, 90];
    let mut data = original.clone();
    dwt53_forward_1d(&mut data);
    dwt53_inverse_1d(&mut data);
    assert_eq!(data, original);
}

#[test]
fn dwt53_roundtrip_length_3() {
    let original = vec![10, 20, 30];
    let mut data = original.clone();
    dwt53_forward_1d(&mut data);
    dwt53_inverse_1d(&mut data);
    assert_eq!(data, original);
}

#[test]
fn dwt53_2d_multi_level_non_power_of_two() {
    // 6x6 with 2 levels
    let w = 6;
    let h = 6;
    let original: Vec<i32> = (0..(w * h) as i32).collect();
    let mut data = original.clone();
    dwt53_forward_2d(&mut data, w, h, 2);
    dwt53_inverse_2d(&mut data, w, h, 2);
    assert_eq!(data, original);
}

// ---------------------------------------------------------------------------
// ---------------------------------------------------------------------------

#[test]
fn dwt53_inverse_extends_symmetrically_at_both_ends() {
    let mut data = vec![10, 20, 4, -2];
    dwt53_inverse_1d(&mut data);
    assert_eq!(data, vec![8, 17, 19, 17]);
}

#[test]
fn dwt53_inverse_at_an_odd_origin() {
    let mut data = vec![10, 3];
    dwt53_inverse_1d_at(&mut data, 1);
    assert_eq!(data, vec![11, 8]);

    let mut data = vec![20, 5, -3];
    dwt53_inverse_1d_at(&mut data, 1);
    assert_eq!(data, vec![24, 19, 16]);
}

#[test]
fn dwt53_single_sample_at_an_odd_index_is_halved() {
    let mut data = vec![14];
    dwt53_inverse_1d_at(&mut data, 3);
    assert_eq!(data, vec![7]);
    dwt53_forward_1d_at(&mut data, 3);
    assert_eq!(data, vec![14]);
    dwt53_inverse_1d_at(&mut data, 4);
    assert_eq!(data, vec![14]);
}

#[test]
fn dwt53_forward_inverse_at_every_origin_parity() {
    for i0 in 0..4u32 {
        for n in 1..12usize {
            let original: Vec<i32> = (0..n).map(|i| ((i * 37 + 5) % 23) as i32 - 11).collect();
            let mut data = original.clone();
            dwt53_forward_1d_at(&mut data, i0);
            dwt53_inverse_1d_at(&mut data, i0);
            assert_eq!(data, original, "i0 {i0}, n {n}");
        }
    }
}

#[test]
fn dwt53_2d_forward_inverse_at_odd_origins() {
    for (x0, y0) in [(1u32, 0u32), (0, 1), (3, 5), (7, 2)] {
        let (w, h) = (13u32, 9u32);
        let rect = Rect {
            x0,
            y0,
            x1: x0 + w,
            y1: y0 + h,
        };
        let original: Vec<i32> = (0..w * h)
            .map(|i| ((i * 29 + 7) % 255) as i32 - 128)
            .collect();
        let mut data = original.clone();
        dwt53_forward_2d_at(&mut data, rect, 3);
        assert_ne!(data, original);
        dwt53_inverse_2d_at(&mut data, rect, 3, &mut InverseScratch::new(rect, 3));
        assert_eq!(data, original, "origin ({x0}, {y0})");
    }
}

const T800_ALPHA: f64 = -1.586_134_342_059_924;
const T800_BETA: f64 = -0.052_980_118_572_961;
const T800_GAMMA: f64 = 0.882_911_075_530_934;
const T800_DELTA: f64 = 0.443_506_852_043_971;
const T800_K: f64 = 1.230_174_104_914_001;

fn pseo(i: i64, i0: i64, i1: i64) -> i64 {
    let period = 2 * (i1 - i0 - 1);
    let m = (i - i0).rem_euclid(period);
    i0 + m.min(period - m)
}

fn t800_1d_sr_97(y: &[f64], i0: i64) -> Vec<f64> {
    let i1 = i0 + y.len() as i64;
    let lo = i0 - 6;
    let at = |i: i64| (i - lo) as usize;
    let yext = |i: i64| y[(pseo(i, i0, i1) - i0) as usize];
    let half = |i: i64| i.div_euclid(2);
    let mut x = vec![0.0; (i1 + 6 - lo) as usize];
    for n in half(i0) - 1..half(i1) + 2 {
        x[at(2 * n)] = T800_K * yext(2 * n);
    }
    for n in half(i0) - 2..half(i1) + 2 {
        x[at(2 * n + 1)] = (1.0 / T800_K) * yext(2 * n + 1);
    }
    for n in half(i0) - 1..half(i1) + 2 {
        x[at(2 * n)] -= T800_DELTA * (x[at(2 * n - 1)] + x[at(2 * n + 1)]);
    }
    for n in half(i0) - 1..half(i1) + 1 {
        x[at(2 * n + 1)] -= T800_GAMMA * (x[at(2 * n)] + x[at(2 * n + 2)]);
    }
    for n in half(i0)..half(i1) + 1 {
        x[at(2 * n)] -= T800_BETA * (x[at(2 * n - 1)] + x[at(2 * n + 1)]);
    }
    for n in half(i0)..half(i1) {
        x[at(2 * n + 1)] -= T800_ALPHA * (x[at(2 * n)] + x[at(2 * n + 2)]);
    }
    (i0..i1).map(|i| x[at(i)]).collect()
}

fn pack_low_high(y: &[f64], i0: u32) -> Vec<f64> {
    let even = (i0 as usize) % 2;
    let low = y.iter().skip(even).step_by(2);
    let high = y.iter().skip(1 - even).step_by(2);
    low.chain(high).copied().collect()
}

fn assert_close(got: &[f64], want: &[f64], tolerance: f64, label: &str) {
    assert_eq!(got.len(), want.len(), "{label}: length");
    for (k, (g, w)) in got.iter().zip(want).enumerate() {
        assert!(
            (g - w).abs() <= tolerance,
            "{label}: sample {k} is {g}, expected {w}"
        );
    }
}

#[test]
fn dwt97_inverse_follows_f7_at_every_origin_parity() {
    for i0 in 0..5u32 {
        for n in 2..15usize {
            let y: Vec<f64> = (0..n).map(|i| ((i * 53 + 11) % 37) as f64 - 18.5).collect();
            let mut data = pack_low_high(&y, i0);
            dwt97_inverse_1d_at(&mut data, i0);
            let want = t800_1d_sr_97(&y, i64::from(i0));
            assert_close(&data, &want, 1e-9, &format!("i0 {i0}, n {n}"));
        }
    }
}

#[test]
fn dwt97_inverse_of_a_constant_low_band_is_that_constant() {
    for i0 in 0..4u32 {
        for n in 2..12usize {
            let n_low = (n + 1 - (i0 as usize % 2)) / 2;
            let mut data: Vec<f64> = (0..n).map(|k| if k < n_low { 7.25 } else { 0.0 }).collect();
            dwt97_inverse_1d_at(&mut data, i0);
            assert_close(&data, &vec![7.25; n], 1e-9, &format!("i0 {i0}, n {n}"));
        }
    }
}

#[test]
fn dwt97_single_sample_at_an_odd_index_is_halved() {
    let mut data = vec![14.0];
    dwt97_inverse_1d_at(&mut data, 3);
    assert_eq!(data, vec![7.0]);
    dwt97_forward_1d_at(&mut data, 3);
    assert_eq!(data, vec![14.0]);
    dwt97_inverse_1d_at(&mut data, 4);
    assert_eq!(data, vec![14.0]);
}

#[test]
fn dwt97_forward_inverse_at_every_origin_parity() {
    for i0 in 0..4u32 {
        for n in 1..12usize {
            let original: Vec<f64> = (0..n).map(|i| ((i * 37 + 5) % 23) as f64 - 11.0).collect();
            let mut data = original.clone();
            dwt97_forward_1d_at(&mut data, i0);
            dwt97_inverse_1d_at(&mut data, i0);
            assert_close(&data, &original, 1e-9, &format!("i0 {i0}, n {n}"));
        }
    }
}

#[test]
fn dwt97_2d_at_odd_origins() {
    for (x0, y0) in [(1u32, 0u32), (0, 1), (3, 5), (7, 2)] {
        let (w, h) = (13u32, 9u32);
        let rect = Rect {
            x0,
            y0,
            x1: x0 + w,
            y1: y0 + h,
        };
        let original: Vec<f64> = (0..w * h)
            .map(|i| ((i * 29 + 7) % 255) as f64 - 128.0)
            .collect();
        let mut data = original.clone();
        dwt97_forward_2d_at(&mut data, rect, 3);
        dwt97_inverse_2d_at(&mut data, rect, 3, &mut InverseScratch::new(rect, 3));
        let label = format!("origin ({x0}, {y0})");
        assert_close(&data, &original, 1e-9, &label);

        let ll = resolution_rect(rect, 3, 0);
        let mut data = vec![0.0; (w * h) as usize];
        for y in 0..ll.y1 - ll.y0 {
            for x in 0..ll.x1 - ll.x0 {
                data[(y * w + x) as usize] = -3.5;
            }
        }
        dwt97_inverse_2d_at(&mut data, rect, 3, &mut InverseScratch::new(rect, 3));
        assert_close(&data, &vec![-3.5; (w * h) as usize], 1e-9, &label);
    }
}

#[test]
fn more_levels_than_coordinate_bits_leave_a_small_component_whole() {
    let original: Vec<i32> = (0..6).map(|i| i * 7 - 9).collect();
    let mut data = original.clone();
    dwt53_forward_2d(&mut data, 3, 2, 65);
    dwt53_inverse_2d(&mut data, 3, 2, 65);
    assert_eq!(data, original);

    let original: Vec<f64> = original.iter().map(|&v| f64::from(v)).collect();
    let mut data = original.clone();
    dwt97_forward_2d(&mut data, 3, 2, 65);
    dwt97_inverse_2d(&mut data, 3, 2, 65);
    assert_close(&data, &original, 1e-9, "9/7, 65 levels");
}
