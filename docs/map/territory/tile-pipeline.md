# tile-pipeline

## What it is
The order of operations that turns one tile's packets into samples: laying out resolutions, sub-bands, precincts and code-blocks; reading the packets; block decoding; dequantization on the irreversible path; the inverse wavelet transform; the inverse colour transform; the DC level shift. The module calls itself the tile decoder (TCD). There is no encoding side (see [public-api](public-api.md)).

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02).

## Design model
Read from the source and run, 2026-12-02.
- Input: the tile's body (its tile-parts' bodies joined), its rectangle on the reference grid, each component's rectangle on its own grid and sub-sampling factors (`TileComponent`, Equation B-12), the coding parameters (`TileCoding`: decomposition levels, code-block exponents, layers, progression order, precinct exponents per resolution, SOP/EPH and code-block style as a `t2::PacketSyntax`, reversible or irreversible, colour transform, and per component a `Quantization`: guard bits and one `StepSize` per sub-band, from that component's QCC or QCD) and `reduce`.
- Geometry follows T.800 B.5 to B.7. Resolution `r`'s rectangle is the tile-component's divided by `2^(NL − r)` with rounding up (`resolution_rect`, B-14); each sub-band's comes from B-15 (`band_rect`); precincts are `2^PPx × 2^PPy` of each resolution, from COD, anchored at (0, 0) (`precinct_count`, B-16), halved in sub-band coordinates above resolution 0; code-blocks are `2^min(xcb, PP')` anchored at (0, 0) and clipped to the band (B-17, B-18). Each band records its step size and Mb = G + ε_b − 1 from its component's quantization (E-2).
- The code-blocks are placed in a buffer of the tile-component's size laid out as [subband-layout](../invariant/subband-layout.md) says: at each resolution, the lower resolution top-left, HL to its right, LH below, HH in the corner, sized by the rules above.
- Before any precinct is allocated, each resolution's precinct counts are computed (`resolution_pi`) and the tile's packet count, precincts × layers, is compared with the body's length, each packet taking at least one byte; a tile that cannot hold its packets is `InvalidData` (#6). `build_resolution` then allocates the precincts and code-blocks from those counts and the resolution rectangle `resolution_pi` computed with them.
- Order, reversible: build the layout → read every packet in the tile's progression order (see [tile-body-format](tile-body-format.md), [packet-order](packet-order.md)) → for each code-block with passes of resolutions `0 ..= NL − reduce`, decode Mb − P bit-planes with `T1::decode_cblk`, handing it the code-block style and its codeword segments, and place it in a buffer the size of resolution `NL − reduce` → inverse 5/3 per component over that resolution's rectangle, for `NL − reduce` levels (see [reduced-resolution-decoding](reduced-resolution-decoding.md)) → inverse RCT on components 0..3 when COD says so and there are at least three → DC level shift (unsigned components only) and clipping to the precision's range, as OpenJPEG's `opj_tcd_dc_level_shift_decode` clips.
- Order, irreversible: the same layout, packets and placement, but each block decoded with `T1::decode_cblk_doubled` → per kept sub-band, the rows of the block buffer dequantized into an `f64` buffer with Δb from the band's step and Rb = precision + log2 gain (`dequantize`, see [quantization](quantization.md)) → inverse 9/7 per component → inverse ICT on components 0..3 under the same condition → each sample rounded to the nearest integer, ties to even, as OpenJPEG's `opj_lrintf` does (T.800 sets no rule) → the same level shift and clipping. A value beyond the `i32` range saturates in the conversion, before clipping.
- Input bound: buffers are sized from SIZ through the tile-component rectangle, at most the image component's; `decode_tile` charges each sample buffer and each record of the tile's resolutions, sub-bands and precincts to the decode's `Budget` before it allocates it, at the capacity allocated (see [allocation-limit](allocation-limit.md)); shifts of grid coordinates saturate at `u32::MAX`. A precinct exponent of 0 above resolution 0 is refused upstream; here it would saturate to 0 rather than underflow.

## Code
- `src/tcd.rs — decode_tile`, `read_packets`, `decode_code_blocks`, `dequantize`, `decode_precinct_band`, `resolution_pi`, `build_resolution`, `level_shift_and_clip`, `resolution_rect`, `band_rect`, `precinct_count`, `TileCoding`, `Quantization`, `TileComponent`, `Rect`, `DEFAULT_PRECINCT_EXP`
- `src/j2k.rs — tile_coding` (builds `TileCoding` from COD and each component's QCD or QCC)
- Tests: `tests/phase8_tcd.rs` (geometry), `tests/reference_fixtures.rs` (the whole pipeline)

## Reference behaviour
- Reversible OpenJPEG fixtures decode to OpenJPEG's samples exactly: 29×23 and 61×45 grey, 29×23 RGB with RCT, 3 to 6 resolutions, 64×64, 16×16 and 8×4 code-blocks, 1 and 3 layers, several tiles, every progression order, precinct sizes from 4×4 to 16×16 that differ per resolution and per axis, every code-block style, and reduced resolutions (`tests/reference_fixtures.rs`, 2026-12-02). Off by one in the guard bits, or the colour transform skipped, turns them red.
- Sub-sampled, offset and mixed-depth fixtures decode equal to OpenJPEG (within 1 for the 9/7 `sub_420_lossy`), each component through its own rectangle and quantization: `depths.j2k` has components of 12, 8 (signed), 4 and 16 (signed) bits with a QCC for each after the first; ignoring the main QCC turns it red (`tests/reference_fixtures.rs`, mutation run 2026-12-03).
- Irreversible OpenJPEG fixtures decode to within 1 of OpenJPEG's samples: `gray_lossy` and `rgb_lossy` with one sample in each differing, `tile_lossy` (tiles, CPRL, precincts, BYPASS and TERMALL) and the reduced `rgb_lossy` and `tile_lossy` with none, `tile_override` with one in 2745, `tile_odd_lossy` (odd tile origins) with three in 2745 (`tests/reference_fixtures.rs`, 2026-12-02; see [reference-comparison](reference-comparison.md)). Halved block values, a missing ICT, a wrong sub-band gain, or truncating instead of rounding turns them red.
- The band geometry is checked against values worked by hand from B-14 to B-16, at even and odd origins (`tests/phase8_tcd.rs`), and so is the position and precinct count each resolution hands to the packet order (`tcd::tests::resolution_origin_and_precinct_counts_follow_b_14_and_b_16`, 2026-12-02): no fixture shows a wrong `y0` there, since the packets it would reorder are identical bytes in each of them.

## Cross-cutting invariants
- [subband-layout](../invariant/subband-layout.md) — `build_resolution` places each band where the inverse wavelet transform reads it.
- [input-bounded-sizes](../invariant/input-bounded-sizes.md) — `decode_tile` compares the packet count with the body length before allocating the precincts.

## Blast radius
- [tile-body-format](tile-body-format.md), [packet-coding](packet-coding.md) — the precinct-band grids built here are what the packet headers are read against.
- [block-coding](block-coding.md) — it is handed the orientation and Mb − P and trusts the values to be exact.
- [wavelet-transform](wavelet-transform.md), [colour-transform](colour-transform.md) — the inverse calls here must stay paired per mode (5/3 with RCT, 9/7 with ICT).
- [quantization](quantization.md) — Mb comes from QCD; the irreversible path dequantizes between the block coder and the wavelet, with Rb taken from the component's precision.
- [reduced-resolution-decoding](reduced-resolution-decoding.md) — a reduced decode would stop the inverse transform early and crop.
- [tiling](tiling.md) — the tile-component rectangle carries the tile's position, so its parity reaches the transform.

## Known holes / open
- Every code-block of every resolution is decoded, also where a caller wants only part of the image (see [region-decoding](region-decoding.md)).
