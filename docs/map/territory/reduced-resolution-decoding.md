# reduced-resolution-decoding

## What it is
Decoding at a lower resolution by discarding the finest `reduce` wavelet levels and returning the remaining LL band.

## Governing decisions
**None.**

## Design model
Read from the source, 2026-12-02. **Not built.** `lib::decode_with_reduce` returns `UnsupportedFeature` for JP2 input with `reduce > 0`, and `j2k::j2k_decode_with_reduce` does for J2K; `reduce == 0` is a full decode.
- What a reduced decode needs is in place: `tcd::resolution_rect` gives resolution `r`'s rectangle by B-14, and `dwt::dwt53_inverse_2d_at` undoes the coarsest levels first, so running it for fewer levels leaves resolution `NL − reduce` at the buffer's top-left.

## Code
- `src/lib.rs — decode_with_reduce`
- `src/j2k.rs — j2k_decode_with_reduce`
- Tests: `tests/phase9_j2k.rs — reduced_resolution_is_refused`, `tests/phase11_api.rs — reduced_resolution_is_unsupported`

## Reference behaviour
**None.**

## Cross-cutting invariants
- [subband-layout](../invariant/subband-layout.md) — a reduced decode would read the lower resolution from the top-left of the buffer, stride the tile-component width.

## Blast radius
- [wavelet-transform](wavelet-transform.md) — the partial inverse depends on which levels the inverse 2D transform undoes when given a smaller level count on the same buffer.
- [tiling](tiling.md) — per-tile ceiling halving of origin and size must tile the reduced image without gaps; an odd tile origin is where that breaks.
- [colour-transform](colour-transform.md) — the inverse colour transform runs after the crop, on the reduced buffers.

## Known holes / open
- Not built. Tracked: #5.
