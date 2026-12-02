# region-decoding

## What it is
`decode_region(data, x0, y0, x1, y1)`: return a rectangle of the image. The roadmap calls it ROI decoding.

## Governing decisions
**None.** `roadmap.md` Step 12.2 lists "partial DWT (partial decode)" under this name; what is built does not do that.

## Design model
Read from the source only.
- It decodes the whole image with `decode`, then copies the rectangle out. No tile, precinct or code-block is skipped, so cost and memory are those of a full decode.
- Region coordinates are on the reference grid; each component's rectangle is divided by its `dx` / `dy`, rounding the far edge up and clamping to the component size.
- The region must be non-empty and inside the image, else `InvalidData`.
- Input bound: the same as [public-api](public-api.md); the crop adds one allocation of the region size.

## Code
- `src/lib.rs — decode_region`
- Tests: `tests/phase12_roi.rs` (on `gray_layers.j2k`)

## Reference behaviour
**None.**

## Cross-cutting invariants
**None.**

## Blast radius
- [public-api](public-api.md) — it assumes `Image.width` / `height` describe component 0 at full resolution.
- [reduced-resolution-decoding](reduced-resolution-decoding.md) — the two cannot be combined: there is no region decode at a reduced size.

## Known holes / open
- The `dx` / `dy` arithmetic is unreachable: sub-sampled codestreams are refused (see [codestream-framing](codestream-framing.md)). Tracked: #6.
- Partial decode, as the roadmap describes it, is not built.
