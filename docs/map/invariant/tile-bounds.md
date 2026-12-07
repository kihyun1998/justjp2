# tile-bounds

## The fact
Tile `(tx, ty)` covers `x` from `max(XTOsiz + tx * XTsiz, XOsiz)` to `min(XTOsiz + (tx + 1) * XTsiz, Xsiz)`, and likewise in `y`. The grid has `ceil((Xsiz - XTOsiz) / XTsiz)` columns, and tile index `i` is column `i % columns`, row `i / columns`. Every component of the tile uses that same rectangle.

## Why it is cross-cutting
The rectangle a tile's samples are decoded into, the position they are placed at in the image, and the grid that numbers the tiles must come from the same formula, or tiles land displaced and nothing fails. Since #5 they do: `j2k::tile_grid` gives the grid, `j2k::tile_rect` the rectangle of an index through it, `j2k::component_rect` the division by the sub-sampling factor, and the placement and the tile decoder both take their rectangles from those, reduced by `j2k::reduced` at a reduced resolution.

## Territories it holds in
- [tiling](../territory/tiling.md) — `j2k::tile_grid`, `tile_rect`, `component_rect`, `reduced`, and the placement in `j2k::j2k_decode_with_budget`; `j2k::check_main_header` caps the grid.
- [codestream-framing](../territory/codestream-framing.md) — `Isot` must name a tile of `tile_grid`.
- [packet-order](../territory/packet-order.md) — the position-led orders start from `tile_rect`'s corner.

## What a violation looks like
A multi-tile image that decodes with tiles displaced, cropped or overlapping, while a single-tile image is unaffected. It reproduces with an image size that is not a multiple of the tile size, or with any non-zero offset.

## Discovery history
- Found by reading, 2026-12-02: three textually parallel blocks in `src/j2k.rs`, two in the encoders, which #3 removed with the private tile body.
- `tests/phase11_compat.rs — compat_multi_tile` computes the tile count a fourth time, inside the test.
- With #5, 2026-12-02: the grid and the rectangle were folded into `tile_grid` and `tile_rect`, which the placement of decoded tiles also uses; `multi_tile.j2k`, `tile_parts.j2k`, `tile_odd.j2k` (odd origins) and the 13×11-tile fixtures decode equal to OpenJPEG, and dropping the vertical placement turns them red.
- With #6, 2026-12-03: image and tile offsets and sub-sampling are decoded; `offset_gray.j2k` and the `sub_offset_*.j2k` fixtures put tile and component origins off every multiple, and placing every component at component 0's origin turns them red. The SIZ checks that keep tile 0's rectangle from ending before it starts are listed in [codestream-framing](../territory/codestream-framing.md).

## Where it will recur
If a function turns a tile index into a rectangle, or a rectangle into a tile index, it is subject to this. `decode_region` maps a rectangle of the image onto each component by the same B-1 rounding (`lib.rs — decode_region`), and a region decode that skips tiles would have to name them by this grid.
