# codestream-framing

## What it is
The J2K codestream outside the tile bodies: the marker segments (SOC, SIZ, COD, QCD, SOT, SOD, EOC and the ones skipped or refused), the main header turned into decoding parameters, and the tile-part that carries the tile's data. T.800 Annex A.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02). That a codestream the decoder cannot decode exactly is refused with `UnsupportedFeature` rather than decoded into a wrong image is the scope of #3 as the maintainer confirmed it (2026-12-02).

## Design model
Read from the source and run, 2026-12-02.
- `read_main_header` walks the main header from SOC to the first SOT, SOD or EOC, parsing SIZ, COD and QCD and skipping every other segment by its length, and returns the codes it skipped. `j2k_read_header` returns only the three segments; `j2k_decode` then checks them (`check_main_header`).
- Skipped and accepted: TLM, PLM, CRG and COM, the informational and pointer segments of T.800 Table A.2. Refused with `UnsupportedFeature`: COC, QCC, RGN, POC, PPM, and any code not in Table A.2 (a Part 2 or Part 15 extension may change decoding).
- SIZ: one tile only (`ceil((Xsiz − XTOsiz) / XTsiz) × ceil((Ysiz − YTOsiz) / YTsiz)` must be 1), no image offset, no sub-sampling, precision at most 30. A zero tile size, a zero sub-sampling factor, an empty image area, a tile offset beyond the image offset (B-3) and a precision above 38 are `InvalidData`.
- COD: Scod bits for precinct sizes, SOP, EPH and any reserved bit, progression orders other than LRCP, any code-block style bit (the HT bit `0x40` among them) and the 9/7 transform are refused; a progression above 4, zero layers, an MCT value above 1, more than 32 levels, code-block exponents above 8 or summing above 8 (T.800 A.6.1) and a transform above 1 are `InvalidData`. `read_cod` skips the precinct-size bytes so the walk stays aligned.
- QCD: a quantization style other than 0 is refused for the reversible transform; fewer than `1 + 3·NL` exponents is `InvalidData`. Guard bits (Sqcd bits 5–7) and each exponent (SPqcd bits 3–7) become the bands' Mb (see [tile-pipeline](tile-pipeline.md)). `read_qcd` skips a byte left over by an odd length.
- The tile-part: `Isot` must be 0; `TPsot` not 0 or `TNsot` above 1 is refused; between SOT and SOD, PLT and COM are skipped, COD, COC, QCD, QCC, RGN, POC and PPT refused, anything else `InvalidData`. The body runs from after SOD to `SOT + Psot`, or to EOC when `Psot` is 0 (A.4.2); a `Psot` that ends before SOD or past the data is `InvalidData`. A second SOT right after the body is refused.
- Tile and tile-component rectangles follow B-7 to B-12 (`max(XTOsiz, XOsiz)`, `min(XTOsiz + XTsiz, Xsiz)`, divided by the sub-sampling factor with rounding up), so lifting a refusal later changes no geometry.
- There is no codestream writer. `write_siz`, `write_cod`, `write_qcd` and `write_sot` remain, used by tests.

## Code
- `src/marker.rs — read_marker`, `SizMarker`, `SizComp`, `read_siz`, `write_siz`, `CodMarker`, `read_cod`, `write_cod`, `QcdMarker`, `read_qcd`, `write_qcd`, `SotMarker`, `read_sot`, `write_sot`, the marker constants
- `src/j2k.rs — J2kHeader`, `j2k_decode`, `j2k_decode_with_reduce`, `j2k_read_header`, `read_main_header`, `check_main_header`, `read_tile_part`, `skip_segment`
- Tests: `tests/phase9_j2k.rs`, `tests/phase11_compat.rs`

## Reference behaviour
- Main headers of the OpenJPEG-made fixtures parse to the expected SIZ and COD values (`tests/phase11_compat.rs`), and the single-tile reversible ones decode exactly (`tests/reference_fixtures.rs`), 2026-12-02.
- Each refusal and each `InvalidData` above is checked by patching one field of `gray_lossless.j2k`, with the error message naming the cause (`tests/phase9_j2k.rs`); the irreversible and multi-tile fixtures are refused (`tests/reference_fixtures.rs — unsupported_fixtures_are_refused`).

## Cross-cutting invariants
- [tile-bounds](../invariant/tile-bounds.md) — the tile rectangle is computed in `j2k_decode`.

## Blast radius
- [tile-body-format](tile-body-format.md) — what the body may contain is what this layer lets through; a refusal lifted here must come with the body syntax it implies.
- [tile-pipeline](tile-pipeline.md) — `TileCoding` and `TileComponent` are the only parameters the decoder gets; a field not carried is a field it cannot honour.
- [quantization](quantization.md) — QCD's exponents and guard bits decide the bit-plane count.
- [jp2-container](jp2-container.md) — IHDR restates SIZ and is not checked against it.
- [htj2k-stub](htj2k-stub.md) — an HT codestream is refused here: its code-block style bit, and CAP as a code outside Table A.2.
- [error-model](error-model.md) — the line between `UnsupportedFeature` (valid, not read yet) and `InvalidData` (not valid) is drawn here.

## Known holes / open
- Several tiles and tile-parts, tile-part headers with COD/QCD, other progressions, POC, precinct sizes, SOP/EPH, code-block styles. Tracked: #5.
- The irreversible transform and quantization styles 1 and 2. Tracked: #4.
- Sub-sampling and image or tile offsets. Tracked: #6.
- COC, QCC and RGN are refused, not read; no issue names them.
- `write_siz` writes `Lsiz` as a `u16` of `38 + 3 * Csiz` without checking the component count fits.
