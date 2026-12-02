# codestream-framing

## What it is
The J2K codestream outside the tile bodies: the marker segments (SOC, SIZ, COD, QCD, SOT, SOD, EOC), the main header built from and turned back into coding parameters, and the walk from tile-part to tile-part.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02); its Annex A is the marker syntax.

## Design model
Read from the source only.
- The writer emits SOC, SIZ, COD, QCD, then one SOT + SOD + body per tile (one tile-part each), then EOC.
- SIZ: `Ssiz` packs the sign in bit 7 and precision minus one in bits 0..6 (`build_siz`, `build_siz_tiled`, undone by `siz_to_components`). Offsets are always written as 0.
- COD is written with a fixed coding style 0, LRCP, code-block style 0, and the 5/3-or-9/7 flag. On read, only decomposition levels, code-block size, layer count, MCT flag and transform are used (`header_to_params`); progression order, coding style (precincts, SOP, EPH) and code-block style are parsed and ignored.
- QCD is written as a placeholder: style 0 with all-zero exponents for reversible, style 2 with every step `0x0020` for irreversible, guard bits 0. The decoder parses QCD, requires it, and uses none of it.
- Any other main-header marker (COC, QCC, POC, COM, CAP, TLM, PLT…) is skipped by its length. Markers inside a tile-part header between SOT and SOD are not accepted: SOD must follow SOT directly.
- A tile body's length is `Psot - 14`; `Psot` of 14 or less means "to the end, minus EOC".
- Input bound: segment lengths bound each read through `SliceReader`; SIZ's size, tile size and component count bound nothing downstream (see [error-model](error-model.md)).

## Code
- `src/marker.rs — read_marker`, `SizMarker`, `SizComp`, `read_siz`, `write_siz`, `CodMarker`, `read_cod`, `write_cod`, `QcdMarker`, `read_qcd`, `write_qcd`, `SotMarker`, `read_sot`, `write_sot`, the marker constants
- `src/j2k.rs — J2kHeader`, `j2k_read_header`, `j2k_encode`, `j2k_decode_with_reduce` (the marker loops), `build_siz`, `build_siz_tiled`, `build_cod`, `build_qcd`, `siz_to_components`, `header_to_params`, `log2_u32`
- Tests: `tests/phase9_j2k.rs`, `tests/phase11_compat.rs`

## Reference behaviour
- Main headers of five OpenJPEG-made files parse to the expected SIZ and COD values (`tests/phase11_compat.rs`, run 2026-12-02). Decoding the same files past the header fails with `InvalidData("encoded tile header truncated")`, so the sample comparisons in `tests/reference_fixtures.rs` are ignored until #3 to #5 (see [reference-comparison](reference-comparison.md)).

## Cross-cutting invariants
- [tile-bounds](../invariant/tile-bounds.md) — the tile walk places each body by its `Isot` index on the grid SIZ declares.

## Blast radius
- [tile-body-format](tile-body-format.md) — what sits between SOD and the next SOT is not what the header declares; honouring more of COD or QCD changes nothing until that body is the standard one.
- [tile-pipeline](tile-pipeline.md) — `header_to_params` is the only source of decode parameters; a field it drops is a field the pipeline cannot honour.
- [quantization](quantization.md) — QCD's written values describe steps that are never applied.
- [jp2-container](jp2-container.md) — IHDR restates SIZ.
- [htj2k-stub](htj2k-stub.md) — a CAP segment or the HT bit in the code-block style is skipped or ignored here, so an HT stream is not rejected at the header.

## Known holes / open
- `siz_to_components` gives every component the full `Xsiz` × `Ysiz` size and ignores `XRsiz` / `YRsiz`: sub-sampled components are not supported, on either side. The encoder also takes the grid size from component 0.
- Image offsets (`XOsiz`, `YOsiz`) are parsed and not subtracted from the image size.
- Multiple tile-parts per tile, and tile-part headers carrying COD/QCD/POC/PLT, are not handled.
- Precincts, SOP and EPH are not handled; the default precinct size is assumed by saying nothing.
- `write_siz` writes `Lsiz` as a `u16` of `38 + 3 * Csiz` without checking the component count fits.
