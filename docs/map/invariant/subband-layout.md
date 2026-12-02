# subband-layout

## The fact
After `n` forward wavelet levels on a `W × H` component, the buffer is still `W × H` with stride `W`, and level sizes follow `w' = (w + 1) / 2`, `h' = (h + 1) / 2`. At each level the current `w × h` rectangle at the top-left holds LL in its top-left `w' × h'`, HL to its right (`w - w'` wide), LH below (`h - h'` high), HH in the remaining corner. Band order, coarsest first, is LL, then HL, LH, HH per level.

## Why it is cross-cutting
The wavelet transform produces this layout and the tile coder reads it back from a description computed separately; neither calls the other for it and no shared function holds it. A change to rounding, to band placement or to the stride in one of them moves coefficients into the wrong band's code-blocks without any error: both sides stay internally consistent, and the round trip breaks only where sizes are odd.

## Territories it holds in
- [wavelet-transform](../territory/wavelet-transform.md) — `dwt53_forward_2d`, `dwt53_inverse_2d`, `dwt97_forward_2d`, `dwt97_inverse_2d` (the `(w + 1) / 2` step and the `[low | high]` packing of the 1D functions).
- [tile-pipeline](../territory/tile-pipeline.md) — `tcd::compute_subbands` (offsets, sizes and band order), and `tcd::band_dimensions`, a second description kept for tests.
- [reduced-resolution-decoding](../territory/reduced-resolution-decoding.md) — `tcd::resolution_size` and the top-left copy in `decode_tile`; `j2k::tile_reduced_origin` applies the same halving to a tile origin.

## What a violation looks like
A lossless round trip that is exact for power-of-two sizes and wrong along the right and bottom edges for odd sizes, or a reduced-resolution image shifted by one sample. It reproduces with any width or height that is odd at some level.

## Discovery history
- Found by reading, 2026-12-02: `tcd::compute_subbands` recomputes the level sizes that `dwt.rs` walks, with no shared helper (`use crate::` in `tcd.rs` imports `dwt` for the transform calls only).
- The subband index stored in each tile-body block header is an index into `compute_subbands`' order, so the order is also part of the private tile format.

## Where it will recur
If a function takes a component size and a level count and derives a band's size, offset or index, it is subject to this. The standard defines band sizes from tile-component coordinates on the reference grid, not from repeated halving of a width, so a conforming implementation will replace this fact, and every site above has to move together.
