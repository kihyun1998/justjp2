# batch-transforms

## What it is
The `simd` module: chunked versions of the reversible colour transform and of the 5/3 predict and update steps, plus two CPU-feature queries. The roadmap's Step 12.4 names it SIMD optimisation.

## Governing decisions
**None.**

## Design model
Read from the source only. **Nothing in `src/` calls this module** (no `simd::` reference outside the file, 2026-12-02); only `tests/phase12_simd.rs` does.
- It contains no SIMD intrinsics and no `unsafe` (grep for `core::arch`, `_mm`, `target_feature`, 2026-12-02). The functions are scalar loops unrolled four at a time, written so the compiler may vectorise them.
- `rct_forward_batch` / `rct_inverse_batch` restate the formulas of [colour-transform](colour-transform.md); `dwt53_predict_batch` / `dwt53_update_batch` restate the lifting steps of [wavelet-transform](wavelet-transform.md) on pre-split arrays.
- `has_sse2` returns a constant per architecture; `has_avx2` uses runtime detection on x86_64. Neither result selects any code path.

## Code
- `src/simd.rs — rct_forward_batch`, `rct_inverse_batch`, `dwt53_predict_batch`, `dwt53_update_batch`, `has_sse2`, `has_avx2`
- Tests: `tests/phase12_simd.rs`

## Reference behaviour
**None.**

## Cross-cutting invariants
**None.**

## Blast radius
- [colour-transform](colour-transform.md), [wavelet-transform](wavelet-transform.md) — a second copy of their arithmetic; a correction there that this file does not follow makes the two disagree the day this file is wired in.
- [crate-packaging](crate-packaging.md) — the README's "no unsafe code" holds only while this stays free of intrinsics.

## Known holes / open
- Not wired in; the codec gains nothing from it.
- The changelog lists "RCT/ICT" batch operations; there is no ICT function here, and no 9/7 one.
- The boundary handling of the batch lifting steps was not read against the scalar transform's.
