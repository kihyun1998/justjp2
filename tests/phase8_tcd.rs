//! Phase 8: tile geometry against T.800 B.5 and B.6, worked by hand.
use justjp2::tcd::{band_rect, precinct_count, resolution_rect, Rect};

fn rect(x0: u32, y0: u32, x1: u32, y1: u32) -> Rect {
    Rect { x0, y0, x1, y1 }
}

#[test]
fn resolutions_round_up_from_the_tile_component() {
    let tc = rect(0, 0, 29, 23);
    assert_eq!(resolution_rect(tc, 2, 0), rect(0, 0, 8, 6));
    assert_eq!(resolution_rect(tc, 2, 1), rect(0, 0, 15, 12));
    assert_eq!(resolution_rect(tc, 2, 2), tc);

    let tc = rect(3, 5, 20, 14);
    assert_eq!(resolution_rect(tc, 2, 1), rect(2, 3, 10, 7));
    assert_eq!(resolution_rect(tc, 2, 0), rect(1, 2, 5, 4));
}

#[test]
fn bands_follow_equation_b15() {
    let tc = rect(0, 0, 29, 23);
    assert_eq!(band_rect(tc, 1, 1, 0), rect(0, 0, 14, 12));
    assert_eq!(band_rect(tc, 1, 0, 1), rect(0, 0, 15, 11));
    assert_eq!(band_rect(tc, 1, 1, 1), rect(0, 0, 14, 11));
    assert_eq!(band_rect(tc, 2, 1, 0), rect(0, 0, 7, 6));
    assert_eq!(band_rect(tc, 2, 0, 1), rect(0, 0, 8, 6));

    let tc = rect(3, 5, 20, 14);
    assert_eq!(band_rect(tc, 1, 1, 0), rect(1, 3, 10, 7));
    assert_eq!(band_rect(tc, 1, 0, 1), rect(2, 2, 10, 7));
}

#[test]
fn low_and_high_bands_tile_each_resolution() {
    for x0 in 0..6u32 {
        for w in 0..9u32 {
            let tc = rect(x0, x0, x0 + w, x0 + w);
            for nl in 1..4u32 {
                for r in 1..=nl {
                    let res = resolution_rect(tc, nl, r);
                    let lower = resolution_rect(tc, nl, r - 1);
                    let hl = band_rect(tc, nl - r + 1, 1, 0);
                    let lh = band_rect(tc, nl - r + 1, 0, 1);
                    let (rw, lw, hw) = (res.x1 - res.x0, lower.x1 - lower.x0, hl.x1 - hl.x0);
                    assert_eq!(lw + hw, rw, "origin {x0}, width {w}, NL {nl}, r {r}");
                    let (rh, lh_, hh) = (res.y1 - res.y0, lower.y1 - lower.y0, lh.y1 - lh.y0);
                    assert_eq!(lh_ + hh, rh, "origin {x0}, height {w}, NL {nl}, r {r}");
                }
            }
        }
    }
}

#[test]
fn precincts_are_anchored_at_zero() {
    assert_eq!(precinct_count(rect(0, 0, 29, 23), 15, 15), (1, 1));
    assert_eq!(precinct_count(rect(0, 0, 70_000, 10), 15, 15), (3, 1));
    assert_eq!(precinct_count(rect(40_000, 0, 70_000, 1), 15, 15), (2, 1));
    assert_eq!(precinct_count(rect(5, 5, 5, 9), 15, 15), (0, 0));
    assert_eq!(precinct_count(rect(3, 0, 10, 4), 2, 2), (3, 1));
}
