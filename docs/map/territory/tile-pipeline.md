# tile-pipeline

## What it is
The order of operations that turns one tile's packets into samples: laying out resolutions, sub-bands, precincts and code-blocks; reading the packets; block decoding; dequantization on the irreversible path; the inverse wavelet transform; the inverse colour transform; the DC level shift. The module calls itself the tile decoder (TCD). There is no encoding side (see [public-api](public-api.md)).

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02).

## Design model
Read from the source and run, 2026-12-02.
- Input: the tile's body, each component's rectangle on its own grid (`TileComponent`, Equation B-12) and the coding parameters (`TileCoding`: decomposition levels, code-block exponents, layers, reversible or irreversible, colour transform, guard bits and one `StepSize` per sub-band).
- Geometry follows T.800 B.5 to B.7. Resolution `r`'s rectangle is the tile-component's divided by `2^(NL − r)` with rounding up (`resolution_rect`, B-14); each sub-band's comes from B-15 (`band_rect`); precincts are `2^15` (the default) anchored at (0, 0) (`precinct_count`, B-16), halved in sub-band coordinates above resolution 0; code-blocks are `2^min(xcb, PP')` anchored at (0, 0) and clipped to the band (B-17, B-18). Each band records its step size and Mb = G + ε_b − 1 from QCD (E-2).
- The code-blocks are placed in a buffer of the tile-component's size laid out as [subband-layout](../invariant/subband-layout.md) says: at each resolution, the lower resolution top-left, HL to its right, LH below, HH in the corner, sized by the rules above.
- Order, reversible: build the layout → read every packet (see [tile-body-format](tile-body-format.md)) → for each code-block with passes, decode Mb − P bit-planes with `T1::decode_cblk` and place it → inverse 5/3 per component over the tile-component's rectangle → inverse RCT on components 0..3 when COD says so and there are at least three → DC level shift (unsigned components only) and clipping to the precision's range, as OpenJPEG's `opj_tcd_dc_level_shift_decode` clips.
- Order, irreversible: the same layout, packets and placement, but each block decoded with `T1::decode_cblk_doubled` → per sub-band, the rows of the block buffer dequantized into an `f64` buffer with Δb from the band's step and Rb = precision + log2 gain (`dequantize`, see [quantization](quantization.md)) → inverse 9/7 per component → inverse ICT on components 0..3 under the same condition → each sample rounded to the nearest integer, ties to even, as OpenJPEG's `opj_lrintf` does (T.800 sets no rule) → the same level shift and clipping. A value beyond the `i32` range saturates in the conversion, before clipping.
- Input bound: buffers are sized from SIZ through the tile-component rectangle, with an overflow check on `width * height` and no cap (see [error-model](error-model.md)); shifts of grid coordinates saturate at `u32::MAX`.

## Code
- `src/tcd.rs — decode_tile`, `read_packets`, `decode_code_blocks`, `dequantize`, `decode_precinct_band`, `build_resolution`, `level_shift_and_clip`, `resolution_rect`, `band_rect`, `precinct_count`, `TileCoding`, `TileComponent`, `TcdComponent`, `Rect`, `DEFAULT_PRECINCT_EXP`
- Tests: `tests/phase8_tcd.rs` (geometry), `tests/reference_fixtures.rs` (the whole pipeline)

## Reference behaviour
- Reversible single-tile OpenJPEG fixtures decode to OpenJPEG's samples exactly: 29×23 and 61×45 grey, 29×23 RGB with RCT, 3 to 6 resolutions, 64×64, 16×16 and 8×4 code-blocks, 1 and 3 layers (`tests/reference_fixtures.rs`, 2026-12-02). Off by one in the guard bits, or the colour transform skipped, turns them red.
- Irreversible single-tile OpenJPEG fixtures, 29×23 grey and RGB with ICT, 3 resolutions, decode to within 1 of OpenJPEG's samples, with one sample in each differing (`tests/reference_fixtures.rs`, 2026-12-02; see [reference-comparison](reference-comparison.md)). Halved block values, a missing ICT, a wrong sub-band gain, or truncating instead of rounding turns them red.
- The band geometry is checked against values worked by hand from B-14 to B-16, at even and odd origins (`tests/phase8_tcd.rs`).

## Cross-cutting invariants
- [subband-layout](../invariant/subband-layout.md) — `build_resolution` places each band where the inverse wavelet transform reads it.

## Blast radius
- [tile-body-format](tile-body-format.md), [packet-coding](packet-coding.md) — the precinct-band grids built here are what the packet headers are read against.
- [block-coding](block-coding.md) — it is handed the orientation and Mb − P and trusts the values to be exact.
- [wavelet-transform](wavelet-transform.md), [colour-transform](colour-transform.md) — the inverse calls here must stay paired per mode (5/3 with RCT, 9/7 with ICT).
- [quantization](quantization.md) — Mb comes from QCD; the irreversible path dequantizes between the block coder and the wavelet, with Rb taken from the component's precision.
- [reduced-resolution-decoding](reduced-resolution-decoding.md) — a reduced decode would stop the inverse transform early and crop.
- [tiling](tiling.md) — the tile-component rectangle carries the tile's position, so its parity reaches the transform.

## Known holes / open
- Precinct sizes other than the default, several tiles, reduced resolution. Tracked: #5.
- Sub-sampled components and offsets reach here as rectangles but are refused upstream. Tracked: #6.
- Every code-block of every resolution is decoded, also where a caller wants only part of the image (see [region-decoding](region-decoding.md)).
