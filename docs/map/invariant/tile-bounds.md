# tile-bounds

## The fact
Tile `(tx, ty)` covers `x` from `max(XTOsiz + tx * XTsiz, XOsiz)` to `min(XTOsiz + (tx + 1) * XTsiz, Xsiz)`, and likewise in `y`. The grid has `ceil((Xsiz - XTOsiz) / XTsiz)` columns, and tile index `i` is column `i % columns`, row `i / columns`. Every component of the tile uses that same rectangle.

## Why it is cross-cutting
The formula is written out three times, in two encoders and one decoder, and none of them calls a shared function for it. The encoder cuts samples out by it and the decoder puts them back by it; if one copy changes (sub-sampling, image offsets, a different clamp), tiles are written to one rectangle and read into another, and nothing fails: sizes still agree with themselves inside each function.

## Territories it holds in
- [tiling](../territory/tiling.md) — `j2k::j2k_encode`, `j2k::j2k_encode_tiled` and `j2k::j2k_decode_with_reduce`, each with its own `t_x0`, `t_y0`, `t_x1`, `t_y1` block and its own grid count.
- [codestream-framing](../territory/codestream-framing.md) — the decoder maps `Isot` to a grid position with the same column count; `build_siz` and `build_siz_tiled` write the offsets the formula reads.

## What a violation looks like
A multi-tile image that decodes with tiles displaced, cropped or overlapping, while a single-tile image is unaffected. It reproduces with an image size that is not a multiple of the tile size, or with any non-zero offset.

## Discovery history
- Found by reading, 2026-12-02: the three blocks in `src/j2k.rs` are textually parallel; `j2k_encode` and `j2k_encode_tiled` duplicate each other almost line for line.
- `tests/phase11_compat.rs — compat_multi_tile` computes the tile count a fourth time, inside the test.

## Where it will recur
If a function turns a tile index into a rectangle, or a rectangle into a tile index, it is subject to this. Per-component tile rectangles (dividing by `XRsiz` / `YRsiz`) are the next place it will be written again.
