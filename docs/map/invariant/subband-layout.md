# subband-layout

## The fact
A tile-component spanning `x0..x1` × `y0..y1` on its own grid is held in a buffer of `(x1 − x0) × (y1 − y0)` with stride `x1 − x0`. Resolution `r` of `NL` is the rectangle divided by `2^(NL − r)` with rounding up (T.800 B-14), its size `wr × hr`. At each resolution `r ≥ 1`, the `wr × hr` region at the top-left holds resolution `r − 1` in its top-left `w(r−1) × h(r−1)`, HL to its right, LH below, HH in the remaining corner, the high-pass bands sized by B-15; `w(r−1) + width(HL) = wr` and likewise down. Band order, coarsest first, is LL, then HL, LH, HH per level, which is also QCD's order.

## Why it is cross-cutting
The tile decoder places each code-block by this layout, and the inverse wavelet transform reads it back. Both take the resolution rectangles from `tcd::resolution_rect`, but the band placement (`tcd::band_rect`, the `buf_x` / `buf_y` offsets) and the transform's `[low | high]` packing are still two descriptions of one layout. A change to band placement, to the packing or to the stride in one of them moves coefficients into the wrong place without any error. The fixture tests catch it only where some size is odd at some level.

## Territories it holds in
- [wavelet-transform](../territory/wavelet-transform.md) — the level walk `forward_2d_at` / `inverse_2d_at` that both the 5/3 and the 9/7 2D functions go through, which calls `tcd::resolution_rect` per level, and the `[low | high]` packing of `interleave` and `deinterleave`, whose low count follows the origin's parity.
- [tile-pipeline](../territory/tile-pipeline.md) — `tcd::resolution_rect`, `tcd::band_rect` and the `buf_x` / `buf_y` offsets `tcd::build_resolution` gives each band, read by the code-block placement and by `tcd::dequantize`; `tests/phase8_tcd.rs — low_and_high_bands_tile_each_resolution` checks the width identity above for origins 0 to 5.
- [reduced-resolution-decoding](../territory/reduced-resolution-decoding.md) — `tcd::decode_tile` keeps resolution `NL − reduce`'s rectangle: the code-blocks of the kept resolutions are placed in a buffer of that size, with that width as the stride, by the same `buf_x` / `buf_y` offsets, which all lie inside it.

## What a violation looks like
A lossless round trip that is exact for power-of-two sizes and wrong along the right and bottom edges for odd sizes, or a reduced-resolution image shifted by one sample. It reproduces with any width or height that is odd at some level.

## Discovery history
- Found by reading, 2026-12-02: `tcd::compute_subbands` recomputes the level sizes that `dwt.rs` walks, with no shared helper (`use crate::` in `tcd.rs` imports `dwt` for the transform calls only).
- With #3, 2026-12-02: the layout moved from repeated halving of a width to the coordinate rules of T.800 B.5, in both places, and `compute_subbands`, `band_dimensions` and `resolution_size` were removed with the private tile body. At #3's review the transform's own B-14 copy (`dwt::reduce_rect`) was replaced by a call to `tcd::resolution_rect`.
- With #4, 2026-12-02: the 9/7 transform dropped its `(w + 1) / 2` halving and goes through the same level walk and packing as the 5/3, so the transform holds one description of the layout for both filters. The tile decoder's dequantization walks the bands by the same `buf_x` / `buf_y` offsets and `band_rect` sizes as the code-block placement.

## Where it will recur
If a function takes a tile-component rectangle and a level count and derives a band's size, offset or index, it is subject to this.
- With #5, 2026-12-02: the reduced decode reuses the band offsets and runs the inverse transform on the reduced rectangle for `NL − reduce` levels; `tcd::resolution_rect` of that rectangle equals the full rectangle's at every kept level (ceiling division composes), and the reduced fixtures, odd tile origins among them, equal OpenJPEG's output.
