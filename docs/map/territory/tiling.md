# tiling

## What it is
Splitting the image into a grid of tiles that are coded independently, and reassembling them on decode.

## Governing decisions
**None.**

## Design model
Read from the source and run, 2026-12-02; image offsets and sub-sampling with #6, 2026-12-03.
- The grid comes from SIZ: `ceil((size - tile offset) / tile size)` tiles per axis (`j2k::tile_grid`, T.800 B-5, B-6). More than 65 535 tiles is `InvalidData`, since `Isot` is 16 bits and stops at 65 534 (Table A.5).
- Tile `i` is column `i % across`, row `i / across`; its rectangle is `max(XTOsiz + p·XTsiz, XOsiz)` to `min(XTOsiz + (p + 1)·XTsiz, Xsiz)` and likewise down (`j2k::tile_rect`, B-7 to B-10). Each component's rectangle is that divided by its sub-sampling factor with rounding up (`j2k::component_rect`, B-12). The tile decoder works on those rectangles, so the tile's position reaches the wavelet transform's parity and the position-led packet orders.
- Each tile's samples are copied into the image at its tile-component rectangle less the image's component rectangle, both on the component grid; at a reduced resolution both are divided by `2^reduce` with rounding up first (see [reduced-resolution-decoding](reduced-resolution-decoding.md)). Rounding up each edge makes the tiles meet without a gap or overlap.
- A tile may come in several tile-parts; their bodies are joined in `TPsot` order before its packets are read (see [codestream-framing](codestream-framing.md)). A tile with no tile-part is `InvalidData` (B.11: each tile has at least one).
- Each tile has its own coding parameters: the main header's COD, COC, QCD, QCC and RGN, or those of its first tile-part header, by component as A.6.1 to A.6.5 give precedence (`j2k::tile_coding`).
- There is no tiling encoder.
- Image and tile offsets and sub-sampling are decoded (#6). The SIZ checks the tile rectangles rest on (B-3, B-4) are listed in [codestream-framing](codestream-framing.md).
- Input bound: a zero tile size is `InvalidData`.

## Code
- `src/j2k.rs — j2k_decode_with_budget` (the placement), `tile_grid`, `tile_rect`, `component_rect`, `reduced`, `tile_coding`, `read_tile_parts`, `check_main_header` (the grid count)
- Tests: `tests/phase9_j2k.rs — a_tile_without_a_tile_part_is_invalid`, `more_tiles_than_a_tile_index_names_are_invalid`, `a_first_tile_that_ends_before_the_image_offset_is_invalid`; `tests/reference_fixtures.rs — sub_sampled_components_with_offsets_in_every_position_order`, `image_and_tile_offsets`, `reduced_sub_sampled_and_offset_components`

## Reference behaviour
- Decoded equal to OpenJPEG 2.5.4's output (`tests/reference_fixtures.rs`, 2026-12-02): `multi_tile.j2k` (61×45, 32×32 tiles, the right and bottom ones partial), `tile_parts.j2k` (the same grid, three tile-parts per tile), `tile_odd.j2k` (23×19 tiles, so tile origins 23, 46, 19 and 38 are odd), the three `rgb_` position-order fixtures (13×11 tiles, three components), and `tile_lossy.j2k` (irreversible, 32×32 tiles, every sample equal); `tile_odd_lossy.j2k` (irreversible, 23×19 tiles) is within 1, 3 of 2745 samples differing. `tile_override.j2k` mixes tiles coded with the main header's parameters and tiles whose tile-part headers carry another COD and QCD; it is within 1 of OpenJPEG, 1 of 2745 samples differing, inside an irreversible tile.
- `offset_gray.j2k` (image offset (7, 5), tile offset (2, 3), 23×19 tiles) and the three `sub_offset_*.j2k` (image offset (5, 3), tile offset (3, 1), 16×16 tiles, components sub-sampled 1×1, 2×2 and 4×2 or 3×2) decode equal to OpenJPEG 2.5.4, each component at its B-1 position, at full resolution and, for `offset_gray` and `sub_offset_rpcl`, at reduce 1 (`tests/reference_fixtures.rs`, 2026-12-03; see [reference-comparison](reference-comparison.md)).
- Turning off the vertical placement of tiles turns every multi-tile test red (mutation run, 2026-12-02). Placing every component at component 0's origin, or reporting a component's `x0` as 0, turns the sub-sampled and offset fixtures red (mutation run, 2026-12-03).

## Cross-cutting invariants
- [tile-bounds](../invariant/tile-bounds.md) — the grid, the tile rectangle and the placement must agree.

## Blast radius
- [reduced-resolution-decoding](reduced-resolution-decoding.md) — reduced tiles are placed by their reduced rectangles; the rounding up there is what keeps them adjacent.
- [tile-pipeline](tile-pipeline.md) — a tile is handed over with its rectangle on the reference grid and its components' rectangles; geometry is derived from those, not from a width and height.
- [packet-order](packet-order.md) — the position-led orders start from the tile's corner on the reference grid.
- [codestream-framing](codestream-framing.md) — the SOT index is the only link between a body and its place.

## Known holes / open
- Tiles are decoded one after another; nothing runs them in parallel.
