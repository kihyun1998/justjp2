# codestream-framing

## What it is
The J2K codestream outside the tile bodies: the marker segments (SOC, SIZ, COD, QCD, SOT, SOD, EOC and the ones skipped or refused), the main and tile-part headers turned into each tile's decoding parameters, and the tile-parts that carry the tiles' data. T.800 Annex A.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02). That a codestream the decoder cannot decode exactly is refused with `UnsupportedFeature` rather than decoded into a wrong image is the scope of #3 as the maintainer confirmed it (2026-12-02).

## Design model
Read from the source and run, 2026-12-02.
- `read_main_header` walks the main header from SOC to the first SOT, SOD or EOC, parsing SIZ, COD and QCD and skipping every other segment by its length, and returns the codes it skipped. `j2k_read_header` returns only the three segments; `j2k_decode_with_reduce` then checks them (`check_main_header` for the markers and SIZ, `tile_coding` for COD and QCD).
- Skipped and accepted: TLM, PLM, CRG and COM, the informational and pointer segments of T.800 Table A.2. Refused with `UnsupportedFeature`: COC, QCC, RGN, POC, PPM, and any code not in Table A.2 (a Part 2 or Part 15 extension may change decoding).
- SIZ: no image offset, no sub-sampling, precision at most 30. A zero tile size, a zero sub-sampling factor, an empty image area, a tile offset beyond the image offset (B-3), more than 65 535 tiles and a precision above 38 are `InvalidData`.
- COD (`check_cod`, for the main header's and each tile's): Scod bits other than precincts, SOP and EPH, and code-block style bits 6 and 7 (outside T.800 Table A.19; Part 15's HT flag is bit 6) are refused; a progression above 4, zero layers, an MCT value above 1, more than 32 levels, code-block exponents above 8 or summing above 8 (T.800 A.6.1), a transform above 1, and a precinct exponent of 0 above resolution 0 (Table A.21) are `InvalidData`. `read_cod` keeps the precinct sizes, one byte per resolution from the NL·LL band, and a COD too short for them is `InvalidData`. `tile_coding` turns a COD and QCD into the tile decoder's `TileCoding`: PPx in the low four bits and PPy in the high four, or 15 for both without Scod bit 0; SOP and EPH from Scod bits 1 and 2; the code-block style as `CblkStyle`.
- QCD and the transform together (`check_quantization`): the 5/3 transform is read with quantization style 0 (no quantization) and the 9/7 with style 1 (derived) or 2 (expounded), the pairs of T.800 Tables A.28 to A.30 (A.29 for the reversible transform only, A.30 for the irreversible only). Any other pairing breaks those tables and is `InvalidData` naming the style and the transform: the 9/7 with style 0, the 5/3 with style 1 or 2, and the reserved styles (maintainer, 2026-12-02; before #4 the 5/3 pairing was refused with `UnsupportedFeature`). `step_sizes` checks the count, fewer than `1 + 3·NL` step sizes for styles 0 and 2, or none for style 1, being `InvalidData`, and turns them into one `StepSize` per sub-band: style 0's exponent from SPqcd bits 3–7, style 2's exponent and mantissa from each 16-bit value, style 1's from the first by E-5 (`quantize::derive_step_sizes`), an exponent that would fall below 0 being `InvalidData`. Guard bits (Sqcd bits 5–7) and the exponents give the bands' Mb; on the 9/7 path the steps are applied (see [tile-pipeline](tile-pipeline.md)). `read_qcd` skips a byte left over by an odd length.
- Tile-parts (`read_tile_parts`): tile-parts follow one another while an SOT comes right after a body; anything else ends the walk. `Isot` beyond the grid, a `TPsot` other than the number of tile-parts of that tile seen so far (A.4.2: in order from 0), and a `TPsot` at or above a non-zero `TNsot` are `InvalidData`. Interleaved tiles are read (B.11). Between SOT and SOD (Figures A.4 and A.5): PLT and COM are skipped; in a tile's first tile-part, one COD and one QCD are read and override the main header's for that tile (A.6.1), a second of either being `InvalidData`; COC, QCC, RGN, POC and PPT are refused; COD, QCD, COC, QCC or RGN in a later tile-part is `InvalidData`; anything else is `InvalidData`. The body runs from after SOD to `SOT + Psot`, or to EOC when `Psot` is 0 (A.4.2), which ends the walk; a `Psot` that ends before SOD or past the data is `InvalidData`. A tile's bodies are joined in order; a tile with none is `InvalidData`.
- Tile and tile-component rectangles follow B-7 to B-12 (see [tiling](tiling.md)).
- There is no codestream writer. `write_siz`, `write_cod`, `write_qcd` and `write_sot` remain, used by tests.

## Code
- `src/marker.rs — read_marker`, `SizMarker`, `SizComp`, `read_siz`, `write_siz`, `CodMarker`, `read_cod`, `write_cod`, `QcdMarker`, `read_qcd`, `write_qcd`, `SotMarker`, `read_sot`, `write_sot`, the marker constants
- `src/j2k.rs — J2kHeader`, `j2k_decode`, `j2k_decode_with_reduce`, `j2k_read_header`, `read_main_header`, `check_main_header`, `check_cod`, `check_quantization`, `tile_coding`, `step_sizes`, `read_tile_parts`, `TileData`, `skip_segment`
- Tests: `tests/phase9_j2k.rs`, `tests/phase11_compat.rs`

## Reference behaviour
- Main headers of the OpenJPEG-made fixtures parse to the expected SIZ and COD values (`tests/phase11_compat.rs`); the reversible ones decode exactly and the irreversible ones to within 1 (`tests/reference_fixtures.rs`), 2026-12-02. Among them: several tiles, three tile-parts per tile, every progression order, precinct sizes, SOP and EPH, and every code-block style flag; `tile_override.j2k` carries COD and QCD in two tiles' tile-part headers (see [reference-comparison](reference-comparison.md)), and ignoring them turns its test red.
- Each refusal and each `InvalidData` above is checked by patching `gray_lossless.j2k`, `gray_lossy.j2k` or `tile_parts.j2k`, with the error message naming the cause (`tests/phase9_j2k.rs`); each check added with #5 (tile-part order and count, the tile-part header markers, the tile count, a missing tile-part, the precinct exponents and count, `reduce`) was turned off once and its test went red (2026-12-02). Precinct sizes of 15 at every resolution decode as the default (`precincts_of_the_default_size_decode_as_the_default`), and a tile-part COD and QCD equal to the main ones change nothing. A style-1 QCD carrying only the LL step decodes as the style-2 QCD with the E-5 steps (`derived_quantization_decodes_as_its_expounded_equivalent`).

## Cross-cutting invariants
- [tile-bounds](../invariant/tile-bounds.md) — the grid and the tile rectangle come from `tile_grid` and `tile_rect`.

## Blast radius
- [tile-body-format](tile-body-format.md) — what the body may contain is what this layer lets through; a refusal lifted here must come with the body syntax it implies.
- [tile-pipeline](tile-pipeline.md) — `TileCoding` and `TileComponent` are the only parameters the decoder gets; a field not carried is a field it cannot honour.
- [quantization](quantization.md) — QCD's exponents and guard bits decide the bit-plane count, and its exponents and mantissas the steps of the irreversible path.
- [jp2-container](jp2-container.md) — IHDR restates SIZ and is not checked against it.
- [htj2k-stub](htj2k-stub.md) — an HT codestream is refused here: its code-block style bit, and CAP as a code outside Table A.2.
- [error-model](error-model.md) — the line between `UnsupportedFeature` (valid, not read yet) and `InvalidData` (not valid) is drawn here.

## Known holes / open
- POC, in the main header or a tile-part header, is refused; no fixture carries one.
- PPM and PPT (packed packet headers) are refused; no issue names them.
- `TNsot` is not compared with the number of tile-parts that arrive; a tile missing tile-parts fails when its packets run out.
- Sub-sampling and image or tile offsets. Tracked: #6.
- COC and RGN are refused, not read; no issue names them.
- QCC is refused, not read, and no issue tracks it: #4 left it out (maintainer, 2026-12-02), since reading it makes the step sizes per component and no fixture or reference output carries one to check that against.
- `write_siz` writes `Lsiz` as a `u16` of `38 + 3 * Csiz` without checking the component count fits.
