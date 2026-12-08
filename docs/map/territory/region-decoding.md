# region-decoding

## What it is
`decode_region(data, x0, y0, x1, y1)`: return a rectangle of the image. The roadmap calls it ROI decoding.

## Governing decisions
- The region is in the pixel coordinates of the decoded image, (0, 0) being the image area's corner, and each component is cropped by B-1's rounding (proposed with #6, accepted by the maintainer, 2026-12-07).

`roadmap.md` Step 12.2 lists "partial DWT (partial decode)" under this name; what is built does not do that.

## Design model
Read from the source and run, 2026-12-03.
- It decodes the whole image with `decode`, then copies the rectangle out. No tile, precinct or code-block is skipped, so cost and memory are those of a full decode.
- Region coordinates are the pixel coordinates of the decoded image, (0, 0) being the image area's corner (`Image.x0`, `y0`). Each component keeps the samples whose reference grid points fall inside the region: both edges are moved to the reference grid by adding the image's corner, divided by the component's `dx` / `dy` rounding up, as B-1 does, and taken relative to the component's first sample. The returned `Image` and each `Component` carry the region's corner in the same terms, and keep the decoded image's `color` and each component's `channel_type` (`tests/phase10_jp2.rs — a_region_keeps_the_colour_space_and_channel_types`, #14).
- The region must be non-empty and inside the image, else `InvalidData`.
- Input bound: the same as [public-api](public-api.md); the crop adds one allocation of the region size.

## Code
- `src/lib.rs — decode_region`
- Tests: `tests/phase12_roi.rs` (on `gray_layers.j2k`; `a_region_keeps_the_samples_of_each_component_inside_it` on `sub_offset_cprl.j2k`, offsets (5, 3) and components 1×1, 2×2 and 3×2, against sample positions worked by hand from B-1; rounding the near edge down, or dropping the image's corner, turns it red, mutation run 2026-12-03)

## Reference behaviour
**None.**

## Cross-cutting invariants
**None.**

## Blast radius
- [public-api](public-api.md) — it reads `Image.x0`, `y0`, `width` and `height` and each component's `x0`, `y0`, `dx` and `dy` as `decode` fills them.
- [reduced-resolution-decoding](reduced-resolution-decoding.md) — the two cannot be combined: there is no region decode at a reduced size.

## Known holes / open
- Partial decode, as the roadmap describes it, is not built.
