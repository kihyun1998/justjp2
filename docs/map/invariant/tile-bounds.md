# tile-bounds

## The fact
Tile `(tx, ty)` covers `x` from `max(XTOsiz + tx * XTsiz, XOsiz)` to `min(XTOsiz + (tx + 1) * XTsiz, Xsiz)`, and likewise in `y`. The grid has `ceil((Xsiz - XTOsiz) / XTsiz)` columns, and tile index `i` is column `i % columns`, row `i / columns`. Every component of the tile uses that same rectangle.

## Why it is cross-cutting
The decoder computes the tile's rectangle in `j2k::j2k_decode` and the grid count separately in `j2k::check_main_header`; nothing shares a function for them. With one tile only, a disagreement between the two shows as a refusal or a wrong-sized image. Once several tiles are read (#5), the rectangle a tile's samples are decoded into and the position they are placed at must come from the same formula, or tiles land displaced and nothing fails.

## Territories it holds in
- [tiling](../territory/tiling.md) — `j2k::j2k_decode` (`tx0`, `ty0`, `tx1`, `ty1` and the per-component division) and `j2k::check_main_header` (the grid count).
- [codestream-framing](../territory/codestream-framing.md) — `Isot` must be 0 while one tile is read.

## What a violation looks like
A multi-tile image that decodes with tiles displaced, cropped or overlapping, while a single-tile image is unaffected. It reproduces with an image size that is not a multiple of the tile size, or with any non-zero offset.

## Discovery history
- Found by reading, 2026-12-02: three textually parallel blocks in `src/j2k.rs`, two in the encoders, which #3 removed with the private tile body.
- `tests/phase11_compat.rs — compat_multi_tile` computes the tile count a fourth time, inside the test.

## Where it will recur
If a function turns a tile index into a rectangle, or a rectangle into a tile index, it is subject to this. Per-component tile rectangles (dividing by `XRsiz` / `YRsiz`) are the next place it will be written again.
