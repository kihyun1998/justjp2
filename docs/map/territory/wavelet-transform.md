# wavelet-transform

## What it is
The discrete wavelet transform, forward and inverse, in one and two dimensions: the reversible 5/3 integer transform and the irreversible 9/7 floating-point transform.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02); its Annex F defines the transforms.

## Design model
Read from the source only; not compared with T.800 or OpenJPEG in this repo.
- 1D: the signal is split into even samples (low) and odd samples (high), lifted, and packed as `[low | high]` in place. Sample 0 is always treated as even.
- 5/3: predict `high[i] -= (low[i] + low[i+1]) >> 1`, then update `low[i] += (high[i-1] + high[i] + 2) >> 2`. The inverse undoes update, then predict.
- 9/7: four lifting steps with `ALPHA`, `BETA`, `GAMMA`, `DELTA`, then low scaled by `1/K` and high by `K`, in `f64`.
- Boundaries: `mirror` reflects an index inside the *low* or *high* array's own index space. The forward and inverse use the same rule, so the pair inverts exactly; that is all the tests check.
- 2D: per level, rows then columns over the current top-left rectangle, with the full component width as the stride; the inverse runs columns then rows from the coarsest rectangle outward. Each row and column is copied into a fresh `Vec` and back.
- A level is skipped only when the rectangle is 1×1.

## Code
- `src/dwt.rs — dwt53_forward_1d`, `dwt53_inverse_1d`, `dwt53_forward_2d`, `dwt53_inverse_2d`, `dwt97_forward_1d`, `dwt97_inverse_1d`, `dwt97_forward_2d`, `dwt97_inverse_2d`, `mirror`
- Tests: `tests/phase4_dwt.rs`

## Reference behaviour
**None.** Every test is forward-then-inverse through this file. No coefficient was compared with one produced by a reference.

## Cross-cutting invariants
- [subband-layout](../invariant/subband-layout.md) — where each band lands in the buffer after the forward transform.

## Blast radius
- [tile-pipeline](tile-pipeline.md) — it calls forward and inverse with the same level count and trusts them to be exact inverses in the 5/3 case.
- [reduced-resolution-decoding](reduced-resolution-decoding.md) — it passes a smaller level count to the inverse and assumes that undoes the coarsest levels.
- [batch-transforms](batch-transforms.md) — it holds a second copy of the 5/3 predict and update steps; a boundary fix here does not reach it.
- [quantization](quantization.md) — the norm tables there describe the gain of a specific filter normalisation; the 9/7 scaling here has to be the one they were computed for.
- [block-coding](block-coding.md) — coefficient growth per level decides how many bit-planes a block has.

## Known holes / open
- The boundary extension looks non-standard. Whole-sample symmetric extension of the interleaved signal gives `x[-1] = x[1]`, which is `high[0]`, and `x[n] = x[n-2]`, which is the last `low` for even `n`. This file takes `high[mirror(-1)]`, which is `high[1]`, and `low[mirror(n_low)]`, which is `low[n_low - 2]`. If so, coefficients at every band edge differ from a standard codec's. Derived by hand from the source; needs confirming against T.800 Annex F.
- The split always starts on an even sample. T.800 decides parity from the tile-component's coordinate on the reference grid, so a tile or band starting at an odd coordinate needs the other phase. Needs confirming against T.800; not reachable today only because tiles and offsets are never odd in the tests.
- Whether the 9/7 normalisation (`K` on the high band) matches the reference was not checked.
- The 9/7 path rounds coefficients to integers in [tile-pipeline](tile-pipeline.md), not here.
