# wavelet-transform

## What it is
The discrete wavelet transform, forward and inverse, in one and two dimensions: the reversible 5/3 integer transform and the irreversible 9/7 floating-point transform.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02); its Annex F defines the transforms.

## Design model
Both read from the source and checked against T.800 (11/2015 edition) F.3, F.4 and the fixtures, 2026-12-02.
- 5/3, 1D: `dwt53_inverse_1d_at(data, i0)` takes the samples of absolute indices `i0 .. i0 + n` packed as `[low | high]`, the low-pass samples being those at even absolute indices (F.3.3), interleaves them, extends the signal by periodic symmetric extension about its first and last sample (Equation F-4, `mirror`), and applies Equation F-5 to the even indices from one before the signal to one past it, then F-6 to the odd ones. A single sample is kept at an even index and halved at an odd one (F.3.6). `dwt53_forward_1d_at` is the inverse (F.4.6, F.4.8.1). Intermediate sums are `i64`; the result is cast back to `i32`, wrapping on overflow rather than panicking.
- 5/3, 2D: `dwt53_inverse_2d_at(data, rect, levels, scratch)` works on a tile-component spanning `rect` on its own grid, stored with stride `rect` width. Each level, from the coarsest, runs HOR_SR over the rows and then VER_SR over the columns of the next finer resolution (F.3.2), the resolution's rectangle coming from `tcd::resolution_rect` (Equation B-14), the function the tile decoder places code-blocks by, and its origin giving the parity. `dwt53_forward_2d_at` runs columns, then rows (F.4.2). `dwt53_inverse_2d` and `dwt53_forward_2d` are the same with the origin at (0, 0).
- Working buffers: the 2D inverse takes them from an `InverseScratch` (one column of `rect`'s height, and two lines of its longer side, the second with the filter's extension, 2 for the 5/3 and `2 * EXT_97` for the 9/7, as `InverseSample` gives them), so that the tile decoder charges them to the decode's limit before they are allocated (`InverseScratch::charged`, see [allocation-limit](allocation-limit.md)); `InverseScratch::new` allocates them uncounted. The 1D functions and the forward transforms allocate their own.
- 9/7, 1D: `dwt97_inverse_1d_at(data, i0)` takes the same `[low | high]` packing by absolute-index parity, interleaves, extends by periodic symmetric extension four samples each side (F-4, Tables F.2 and F.3), and applies the six steps of Equation F-7 in `f64`: even indices scaled by K and odd ones by 1/K, then the δ, γ, β and α lifting steps alternately on even and odd indices, each over a range one sample narrower on each side than the last, which covers the ranges F.3.8.2 gives. A single sample is kept at an even index and halved at an odd one (F.3.6). The constants are T.800 Table F.4's to 15 decimals. `dwt97_forward_1d_at` is the inverse (F.4.6, F.4.8.2: α, β, γ, δ, then odd by K and even by 1/K).
- 9/7, 2D: `dwt97_inverse_2d_at` and `dwt97_forward_2d_at` walk the levels exactly as the 5/3 functions do; the two transforms share the level walk, the row and column passes, the interleaving and the extension, and differ only in the 1D function. The 9/7 steps are linear, so rows-then-columns and columns-then-rows differ only in floating-point rounding; the order is T.800's. `dwt97_inverse_2d` and `dwt97_forward_2d` are the same with the origin at (0, 0).

## Code
- `src/dwt.rs — dwt53_forward_1d_at`, `dwt53_inverse_1d_at`, `dwt53_forward_2d_at`, `dwt53_inverse_2d_at`, `dwt53_forward_1d`, `dwt53_inverse_1d`, `dwt53_forward_2d`, `dwt53_inverse_2d`, `dwt97_forward_1d_at`, `dwt97_inverse_1d_at`, `dwt97_forward_2d_at`, `dwt97_inverse_2d_at`, `dwt97_forward_1d`, `dwt97_inverse_1d`, `dwt97_forward_2d`, `dwt97_inverse_2d`, `InverseSample`, `InverseScratch`, `InverseScratch::new`, `InverseScratch::charged`, `mirror`, `interleave`, `deinterleave`, `lift`, `forward_2d_at`, `inverse_2d_at`
- Tests: `tests/phase4_dwt.rs`

## Reference behaviour
- The 5/3 inverse reproduces OpenJPEG's output on every reversible fixture (`tests/reference_fixtures.rs`, 2026-12-02); running columns before rows, or the old left extension, turns those tests red.
- `tests/phase4_dwt.rs` checks the 5/3 inverse against values worked by hand from F-5 and F-6, at even and odd origins, and forward-then-inverse at every origin parity.
- The 9/7 inverse reproduces OpenJPEG's output on the irreversible fixtures to within 1 (`tests/reference_fixtures.rs`, 2026-12-02; see [reference-comparison](reference-comparison.md) for the bound).
- `tests/phase4_dwt.rs` checks the 9/7 inverse against a second transcription of F-3, F-4 and F-7 in absolute indices with the exact step ranges, at origins 0 to 4 and lengths 2 to 14; checks that a constant low band and a zero high band give that constant at every origin and length (the Table F.4 constants satisfy K·(1 + 4βγ) = 1 and −2K(γ + α(1 + 4βγ)) = 1); and checks forward-then-inverse at every origin parity, in 1D and 2D. Ignoring the origin's parity, the clamped edge in place of the symmetric one, swapped K and 1/K, a narrower lifting range, a wrong δ, or not halving a single odd sample each turn a test red (2026-12-02).

## Cross-cutting invariants
- [subband-layout](../invariant/subband-layout.md) — where each band sits in the buffer the inverse reads.

## Blast radius
- [tile-pipeline](tile-pipeline.md) — it places the bands by the same coordinate rules and calls the inverse with the tile-component's rectangle.
- [reduced-resolution-decoding](reduced-resolution-decoding.md) — a reduced decode stops after fewer levels; `dwt53_inverse_2d_at` undoes the coarsest levels first, so stopping early leaves a lower resolution at the top-left.
- [batch-transforms](batch-transforms.md) — it holds a second copy of the 5/3 predict and update steps, on arrays its caller extends.
- [quantization](quantization.md) — Δb includes the sub-band gain of Table E.1 because the inverse 9/7 scales by K and 1/K as F-7 does; changing the scaling here changes the steps the decoder needs. The norm tables there describe the gain of a specific filter normalisation.
- [block-coding](block-coding.md) — coefficient growth per level decides how many bit-planes a block has.

## Known holes / open
- The 9/7 at odd origins is checked against OpenJPEG by one fixture, `tile_odd_lossy.j2k` (23×19 tiles, 8-bit, within 1, 3 of 2745 samples differing by 1; ignoring the origin's parity in the 9/7 inverse turns it red, 2026-12-02), and against T.800 through the second transcription in `tests/phase4_dwt.rs`. Odd origins from image offsets and sub-sampling reach the 5/3 in `offset_gray.j2k` and the `sub_offset_*.j2k` fixtures, decoded exactly (2026-12-03); no 9/7 fixture has an image offset.
- The forward transforms have no caller in `src/` since the encoder is withdrawn.
