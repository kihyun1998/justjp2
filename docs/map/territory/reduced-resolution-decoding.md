# reduced-resolution-decoding

## What it is
Decoding at a lower resolution by discarding the finest `reduce` wavelet levels and returning the remaining LL band.

## Governing decisions
**None.**

## Design model
Read from the source only.
- `tcd::decode_tile` clamps `reduce` to the number of decomposition levels, runs the inverse transform with `num_decomp - reduce` as its level count, then copies the top-left `resolution_size(width, height, reduce)` rectangle of the full-size buffer.
- Every code-block is still entropy-decoded, including those of the discarded bands; the saving is only in the inverse transform.
- `j2k::j2k_decode_with_reduce` sizes the output with `tcd::resolution_size` and places each tile at `tile_reduced_origin`, which halves the tile origin with the same ceiling rule.
- Input bound: `reduce` is caller-supplied and clamped; the buffers are still allocated at full size first.

## Code
- `src/tcd.rs — decode_tile` (the `reduce` branches), `resolution_size`
- `src/j2k.rs — j2k_decode_with_reduce`, `tile_reduced_origin`
- `src/lib.rs — decode_with_reduce`
- Tests: `tests/phase9_j2k.rs — reduce_resolution_decode`

## Reference behaviour
**None.**

## Cross-cutting invariants
- [subband-layout](../invariant/subband-layout.md) — the copy assumes the LL band of level `reduce` sits at the top-left with the full component width as stride.

## Blast radius
- [wavelet-transform](wavelet-transform.md) — the partial inverse depends on which levels the inverse 2D transform undoes when given a smaller level count on the same buffer.
- [tiling](tiling.md) — per-tile ceiling halving of origin and size must tile the reduced image without gaps; an odd tile origin is where that breaks.
- [colour-transform](colour-transform.md) — the inverse colour transform runs after the crop, on the reduced buffers.

## Known holes / open
- JP2 input ignores `reduce` (see [public-api](public-api.md)); only raw J2K honours it.
- `dwt::dwt53_inverse_2d(data, w, h, levels)` builds its size list from the full size downward and stops after `levels` entries, so with a smaller `levels` it inverts the *finest* levels' rectangles, not the coarsest ones the reduced image needs. Read from the source, not run; the one test asserts only the output dimensions and sample count, never a sample value.
- Reduced output with more than one tile is untested.
