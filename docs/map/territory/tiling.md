# tiling

## What it is
Splitting the image into a grid of tiles that are coded independently, and reassembling them on decode.

## Governing decisions
**None.**

## Design model
Read from the source only.
- The grid comes from SIZ: `ceil((size - tile offset) / tile size)` tiles per axis, numbered row-major; tile `i` sits at column `i % num_tiles_x`, row `i / num_tiles_x`.
- `j2k_encode` always writes one tile the size of the image. Only `j2k_encode_tiled` takes a tile size, and the public `encode` does not call it, so multi-tile output is reachable only through the `j2k` module.
- Each tile is cut out of every component at the same rectangle and coded with the tile's own width and height as the component size. Tiles share no state.
- The decoder walks tile-parts in stream order and writes each decoded tile into the output at its grid position, clipping to the output size.
- Input bound: tile count and tile size come from SIZ unchecked; a tile index `Isot` beyond the grid is not rejected, it produces a rectangle computed past the image (see [error-model](error-model.md)).

## Code
- `src/j2k.rs — j2k_encode_tiled`, `j2k_encode`, `j2k_decode_with_reduce` (grid and placement), `ceil_div`, `tile_reduced_origin`
- Tests: `tests/phase9_j2k.rs` (multi-tile cases), `tests/phase12_threads.rs`

## Reference behaviour
- `tests/fixtures/multi_tile.j2k` (61×45, 32×32 tiles, the right and bottom ones partial) has its header parsed and its tile count computed in the test itself (`tests/phase11_compat.rs — compat_multi_tile`). Its decode is compared with OpenJPEG's output in `tests/reference_fixtures.rs — multi_tile`, ignored until #5.

## Cross-cutting invariants
- [tile-bounds](../invariant/tile-bounds.md) — the rectangle of a tile is computed in three places.

## Blast radius
- [parallel-tile-encoding](parallel-tile-encoding.md) — it relies on tiles sharing no state and on the result order matching the grid order.
- [reduced-resolution-decoding](reduced-resolution-decoding.md) — reduced tiles are placed by halving the full-size origin.
- [tile-pipeline](tile-pipeline.md) — a tile is handed over as if it were a whole image; anything the pipeline derives from the component size is derived per tile.
- [codestream-framing](codestream-framing.md) — the SOT index is the only link between a body and its place.

## Known holes / open
- The multi-tile round trip is accepted with a larger error than the single-tile one: `tests/phase9_j2k.rs` allows 3 against 1. Why tiling raises the error was not investigated.
- Tile-component rectangles ignore sub-sampling, as everywhere (see [codestream-framing](codestream-framing.md)).
- A tile missing from the stream leaves zeros in the output without an error.
