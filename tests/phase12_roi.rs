//! Phase 12.2: Region of Interest (ROI) decoding tests.

mod common;

use common::fixture;
use justjp2::{decode, decode_region};

const W: u32 = 61;
const H: u32 = 45;

fn assert_region_matches_full(x0: u32, y0: u32, x1: u32, y1: u32) {
    let bytes = fixture("gray_layers.j2k");
    let full = decode(&bytes).expect("full decode");
    let region = decode_region(&bytes, x0, y0, x1, y1).expect("decode_region");
    let (w, h) = (x1 - x0, y1 - y0);
    assert_eq!((region.width, region.height), (w, h));
    assert_eq!(
        (region.components[0].width, region.components[0].height),
        (w, h)
    );
    assert_eq!(region.components[0].data.len(), (w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let got = region.components[0].data[(y * w + x) as usize];
            let want = full.components[0].data[((y0 + y) * W + x0 + x) as usize];
            assert_eq!(got, want, "mismatch at ({x}, {y})");
        }
    }
}

#[test]
fn decode_region_full() {
    assert_region_matches_full(0, 0, W, H);
}

#[test]
fn decode_region_quadrant() {
    assert_region_matches_full(0, 0, 30, 22);
}

#[test]
fn decode_region_center() {
    assert_region_matches_full(16, 16, 48, 40);
}

#[test]
fn decode_region_single_pixel() {
    assert_region_matches_full(10, 20, 11, 21);
}

#[test]
fn decode_region_invalid_empty() {
    let bytes = fixture("gray_layers.j2k");
    // x0 >= x1 should fail
    assert!(decode_region(&bytes, 10, 10, 10, 20).is_err());
    // y0 >= y1 should fail
    assert!(decode_region(&bytes, 10, 20, 20, 20).is_err());
}

#[test]
fn decode_region_out_of_bounds() {
    let bytes = fixture("gray_layers.j2k");
    // Region extending beyond image bounds should fail
    assert!(decode_region(&bytes, 0, 0, W + 1, H).is_err());
    assert!(decode_region(&bytes, 0, 0, W, H + 1).is_err());
}
