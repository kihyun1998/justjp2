# tiling

## What it is
Splitting the image into a grid of tiles that are coded independently, and reassembling them on decode.

## Governing decisions
**None.**

## Design model
Read from the source and run, 2026-12-02.
- The grid comes from SIZ: `ceil((size - tile offset) / tile size)` tiles per axis (`j2k::tile_grid`, T.800 B-5, B-6). More than 65 535 tiles is `InvalidData`, since `Isot` is 16 bits and stops at 65 534 (Table A.5).
- Tile `i` is column `i % across`, row `i / across`; its rectangle is `max(XTOsiz + p·XTsiz, XOsiz)` to `min(XTOsiz + (p + 1)·XTsiz, Xsiz)` and likewise down (`j2k::tile_rect`, B-7 to B-10). Each component's rectangle is that divided by its sub-sampling factor with rounding up (`j2k::component_rect`, B-12). The tile decoder works on those rectangles, so the tile's position reaches the wavelet transform's parity and the position-led packet orders.
- Each tile's samples are copied into the image at its tile-component rectangle less the image's component rectangle, both on the component grid; at a reduced resolution both are divided by `2^reduce` with rounding up first (see [reduced-resolution-decoding](reduced-resolution-decoding.md)). Rounding up each edge makes the tiles meet without a gap or overlap.
- A tile may come in several tile-parts; their bodies are joined in `TPsot` order before its packets are read (see [codestream-framing](codestream-framing.md)). A tile with no tile-part is `InvalidData` (B.11: each tile has at least one).
- Each tile has its own coding parameters: the main header's COD and QCD, or those of its first tile-part header (`j2k::tile_coding`).
- There is no tiling encoder.
- Input bound: a zero tile size is `InvalidData`.

## Code
- `src/j2k.rs — j2k_decode_with_reduce` (the placement), `tile_grid`, `tile_rect`, `component_rect`, `reduced`, `tile_coding`, `read_tile_parts`, `check_main_header` (the grid count)
- Tests: `tests/phase9_j2k.rs — a_tile_without_a_tile_part_is_invalid`, `more_tiles_than_a_tile_index_names_are_invalid`

## Reference behaviour
- Decoded equal to OpenJPEG 2.5.4's output (`tests/reference_fixtures.rs`, 2026-12-02): `multi_tile.j2k` (61×45, 32×32 tiles, the right and bottom ones partial), `tile_parts.j2k` (the same grid, three tile-parts per tile), `tile_odd.j2k` (23×19 tiles, so tile origins 23, 46, 19 and 38 are odd), the three `rgb_` position-order fixtures (13×11 tiles, three components), and `tile_lossy.j2k` (irreversible, 32×32 tiles, every sample equal); `tile_odd_lossy.j2k` (irreversible, 23×19 tiles) is within 1, 3 of 2745 samples differing. `tile_override.j2k` mixes tiles coded with the main header's parameters and tiles whose tile-part headers carry another COD and QCD; it is within 1 of OpenJPEG, 1 of 2745 samples differing, inside an irreversible tile.
- Turning off the vertical placement of tiles turns every multi-tile test red (mutation run, 2026-12-02).

## Cross-cutting invariants
- [tile-bounds](../invariant/tile-bounds.md) — the grid, the tile rectangle and the placement must agree.

## Blast radius
- [reduced-resolution-decoding](reduced-resolution-decoding.md) — reduced tiles are placed by their reduced rectangles; the rounding up there is what keeps them adjacent.
- [tile-pipeline](tile-pipeline.md) — a tile is handed over with its rectangle on the reference grid and its components' rectangles; geometry is derived from those, not from a width and height.
- [packet-order](packet-order.md) — the position-led orders start from the tile's corner on the reference grid.
- [codestream-framing](codestream-framing.md) — the SOT index is the only link between a body and its place.

## Known holes / open
- Image offsets and sub-sampled components are refused, and with the image offset at 0 the tile offset is too (B-3 keeps it at or below the image offset). With them the placement subtracts a non-zero image origin, and each component its own origin, which no fixture checks: giving every component the first one's origin leaves every test green (mutation run, 2026-12-02). Tracked: #6.
- Tiles are decoded one after another; nothing runs them in parallel.
