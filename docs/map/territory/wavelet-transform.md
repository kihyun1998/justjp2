# wavelet-transform

## What it is
The discrete wavelet transform, forward and inverse, in one and two dimensions: the reversible 5/3 integer transform and the irreversible 9/7 floating-point transform.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02); its Annex F defines the transforms.

## Design model
5/3 read from the source and checked against T.800 (11/2015 edition) F.3 and the fixtures, 2026-12-02; 9/7 read from the source only.
- 5/3, 1D: `dwt53_inverse_1d_at(data, i0)` takes the samples of absolute indices `i0 .. i0 + n` packed as `[low | high]`, the low-pass samples being those at even absolute indices (F.3.3), interleaves them, extends the signal by periodic symmetric extension about its first and last sample (Equation F-4, `mirror`), and applies Equation F-5 to the even indices from one before the signal to one past it, then F-6 to the odd ones. A single sample is kept at an even index and halved at an odd one (F.3.6). `dwt53_forward_1d_at` is the inverse (F.4.6, F.4.8.1). Intermediate sums are `i64`; the result is cast back to `i32`, wrapping on overflow rather than panicking.
- 5/3, 2D: `dwt53_inverse_2d_at(data, rect, levels)` works on a tile-component spanning `rect` on its own grid, stored with stride `rect` width. Each level, from the coarsest, runs HOR_SR over the rows and then VER_SR over the columns of the next finer resolution (F.3.2), the resolution's rectangle coming from `tcd::resolution_rect` (Equation B-14), the function the tile decoder places code-blocks by, and its origin giving the parity. `dwt53_forward_2d_at` runs columns, then rows (F.4.2). `dwt53_inverse_2d` and `dwt53_forward_2d` are the same with the origin at (0, 0).
- 9/7: four lifting steps with `ALPHA`, `BETA`, `GAMMA`, `DELTA`, then low scaled by `1/K` and high by `K`, in `f64`; boundaries through the same `mirror`, but applied inside the low or high array's own index space; 2D runs columns before rows on the inverse; a level is skipped only when the rectangle is 1×1.

## Code
- `src/dwt.rs — dwt53_forward_1d_at`, `dwt53_inverse_1d_at`, `dwt53_forward_2d_at`, `dwt53_inverse_2d_at`, `dwt53_forward_1d`, `dwt53_inverse_1d`, `dwt53_forward_2d`, `dwt53_inverse_2d`, `mirror`, `interleave`, `dwt97_forward_1d`, `dwt97_inverse_1d`, `dwt97_forward_2d`, `dwt97_inverse_2d`
- Tests: `tests/phase4_dwt.rs`

## Reference behaviour
- The 5/3 inverse reproduces OpenJPEG's output on every reversible fixture (`tests/reference_fixtures.rs`, 2026-12-02); running columns before rows, or the old left extension, turns those tests red.
- `tests/phase4_dwt.rs` checks the 5/3 inverse against values worked by hand from F-5 and F-6, at even and odd origins, and forward-then-inverse at every origin parity.

## Cross-cutting invariants
- [subband-layout](../invariant/subband-layout.md) — where each band sits in the buffer the inverse reads.

## Blast radius
- [tile-pipeline](tile-pipeline.md) — it places the bands by the same coordinate rules and calls the inverse with the tile-component's rectangle.
- [reduced-resolution-decoding](reduced-resolution-decoding.md) — a reduced decode stops after fewer levels; `dwt53_inverse_2d_at` undoes the coarsest levels first, so stopping early leaves a lower resolution at the top-left.
- [batch-transforms](batch-transforms.md) — it holds a second copy of the 5/3 predict and update steps, on arrays its caller extends.
- [quantization](quantization.md) — the norm tables there describe the gain of a specific filter normalisation; the 9/7 scaling here has to be the one they were computed for.
- [block-coding](block-coding.md) — coefficient growth per level decides how many bit-planes a block has.

## Known holes / open
- The 9/7 transform keeps the old shape: extension inside the low and high arrays, columns before rows on the inverse, no parity from the origin. Whether its `K` normalisation matches the reference was not checked. Tracked: #4.
- Nothing calls the 9/7 transform since the tile decoder refuses irreversible codestreams and the encoder is withdrawn.
