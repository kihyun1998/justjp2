# tile-pipeline

## What it is
The order of operations on one tile's samples, in both directions: level shift, colour transform, wavelet transform, cutting each subband into code-blocks, and block coding. The module calls itself the tile coder/decoder (TCD).

## Governing decisions
**None.**

## Design model
Read from the source only.
- Encode order: DC level shift (unsigned components only, by `2^(precision-1)`) → colour transform (when `use_mct` and three or more components) → forward wavelet per component → block-code each code-block. Decode is the exact reverse.
- Sample buffers are `Vec<i32>` per component at the tile's size. The irreversible path converts to `f32` for the colour transform and to `f64` for the wavelet, rounding back to `i32` after each; the rounded wavelet coefficients are coded as they are. No quantization step exists on either side (see [quantization](quantization.md)).
- Code-blocks are cut per subband from the subband's own top-left corner in steps of the nominal code-block size; edge blocks are smaller. There are no precincts and no alignment of blocks to a global grid.
- Every code-block is coded with `CblkStyle::empty()` and decoded with `roishift` 0, whatever COD says.
- `TcdParams.num_layers` is carried and never read here.
- Input bound: buffers are sized from the component sizes passed in; on decode those come from SIZ unchecked (see [error-model](error-model.md)).

## Code
- `src/tcd.rs — encode_tile`, `decode_tile`, `TcdParams`, `TcdComponent`, `TileData`, `EncodedTile`, `compute_subbands`, `extract_cblk`, `place_cblk`, and the geometry helpers `num_subbands`, `resolution_size`, `codeblock_count`, `band_dimensions`
- Tests: `tests/phase8_tcd.rs`

## Reference behaviour
- A 16×16 image encoded here decodes elsewhere as flat grey 128, and 0 decodes here as -1: kihyun1998/justpdf#230 (2026-10-06). Tracked: #1. Flat mid-grey is what a decoder produces when it reads no coefficients and only undoes the level shift.

## Cross-cutting invariants
- [subband-layout](../invariant/subband-layout.md) — `compute_subbands` must describe where the wavelet transform put each band.

## Blast radius
- [tile-body-format](tile-body-format.md) — the body stores each block's position in samples as this file computed it; a change to how blocks are cut changes what the stored offsets mean.
- [block-coding](block-coding.md) — the pipeline passes the band orientation and trusts the returned bit-plane count; the colour and wavelet stages must leave values that fit the coder's 31-bit magnitude.
- [wavelet-transform](wavelet-transform.md), [colour-transform](colour-transform.md) — the forward and inverse calls here must stay paired per mode (5/3 with RCT, 9/7 with ICT).
- [reduced-resolution-decoding](reduced-resolution-decoding.md) — it is a branch inside `decode_tile`.
- [parallel-tile-encoding](parallel-tile-encoding.md) — `encode_tile` runs on several threads at once.
- [quantization](quantization.md) — wiring it in means a new stage between the wavelet and the block coder, on both sides.

## Known holes / open
- The reversible path is not lossless end to end: `tests/phase8_tcd.rs` accepts an error of 1 (gray) and 4 (RGB) for it. Cause in [block-coding](block-coding.md).
- `EncodedTile.numbps` is filled on encode and ignored on decode (the decoder is handed zeros by `j2k`).
- `band_dimensions`, `codeblock_count` and `num_subbands` exist "for tests" (the section comment) and are not what `compute_subbands` uses; two descriptions of one geometry.
