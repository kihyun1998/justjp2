# tiling

## What it is
Splitting the image into a grid of tiles that are coded independently, and reassembling them on decode.

## Governing decisions
**None.**

## Design model
Read from the source, 2026-12-02.
- The grid comes from SIZ: `ceil((size - tile offset) / tile size)` tiles per axis. The decoder reads only a grid of one tile: anything else is refused with `UnsupportedFeature` in [codestream-framing](codestream-framing.md), and an `Isot` other than 0 is `InvalidData`.
- The one tile's rectangle is `max(XTOsiz, XOsiz)` to `min(XTOsiz + XTsiz, Xsiz)` (T.800 B-7 to B-10) and each component's is that divided by its sub-sampling factor with rounding up (B-12); the tile decoder works on those rectangles, so the tile's position reaches the wavelet transform's parity.
- There is no tiling encoder.
- Input bound: a zero tile size is `InvalidData`.

## Code
- `src/j2k.rs — j2k_decode` (the tile rectangle), `check_main_header` (the grid count)
- Tests: `tests/phase9_j2k.rs — image_geometry_not_read_is_refused`

## Reference behaviour
- `tests/fixtures/multi_tile.j2k` (61×45, 32×32 tiles, the right and bottom ones partial) has its header parsed and its tile count computed in the test itself (`tests/phase11_compat.rs — compat_multi_tile`). Its decode is compared with OpenJPEG's output in `tests/reference_fixtures.rs — multi_tile`, ignored until #5; today it is refused (`unsupported_fixtures_are_refused`).

## Cross-cutting invariants
- [tile-bounds](../invariant/tile-bounds.md) — the rectangle of a tile is computed in three places.

## Blast radius
- [reduced-resolution-decoding](reduced-resolution-decoding.md) — reduced tiles would be placed by their resolution rectangles.
- [tile-pipeline](tile-pipeline.md) — a tile is handed over with its rectangle on the component grid; geometry is derived from that rectangle, not from a width and height.
- [codestream-framing](codestream-framing.md) — the SOT index is the only link between a body and its place.

## Known holes / open
- Several tiles are refused, not decoded. Tracked: #5.
