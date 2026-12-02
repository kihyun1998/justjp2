# block-coding

## What it is
Tier-1 coding: turning one code-block of wavelet coefficients into bytes and back, bit-plane by bit-plane, in three passes (significance propagation, magnitude refinement, cleanup) driven by context modelling. The module doc names it the EBCOT block coder of T.800 Annex D.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02).

## Design model
Read from the source only; none of it was compared with T.800 or OpenJPEG in this repo.
- Coefficients are held as sign-magnitude `u32` (bit 31 the sign). State per sample is a struct of four booleans (significant, sign, refined, visited) on a grid with a one-sample border.
- The bit-plane count is the position of the highest set bit of the largest magnitude in the block. The first pass is a cleanup pass; the total is `3 * numbps - 2`.
- 19 contexts: zero-coding 0..8, sign 9..13, magnitude refinement 14..16, aggregation 17, uniform 18. Initial states: uniform 46, aggregation 3, zero-coding context 0 at 4, the rest 0 (`init_mqc_contexts_enc`, `init_mqc_contexts_dec` — two copies of one table).
- The significance and refinement passes scan the block in raster order, row by row (`for y { for x`). The cleanup pass scans in stripes of four rows, column by column. T.800 scans every pass in stripes; this difference changes which neighbours are already significant when a sample is visited. Needs confirming against T.800.
- Of the `CblkStyle` flags, `TERMALL` and `RESET` change behaviour. `BYPASS`, `VSC`, `PTERM` and `SEGSYM` are declared and no code reads them (grep, 2026-12-02); the pipeline passes none.
- The decoder reconstructs at the midpoint: a sample becoming significant at bit-plane `b` is set to `1.5 * 2^b`, and each refinement adds or subtracts `2^(b-1)`. At bit-plane 0 that step is 0, so the half-step added at bit-plane 1 is never removed.
- Input bound: block size comes from the caller; `decode_cblk` reads pass and bit-plane counts as given and loops until bit-plane 0.

## Code
- `src/t1.rs — T1`, `T1::encode_cblk`, `T1::decode_cblk`, `T1::get_zc_ctx`, `T1::get_sc_ctx_and_spb`, `T1::get_mag_ctx`, `T1::get_numbps`, `T1::set_data_from_i32`, `T1::get_data_as_i32`, `CblkStyle`, `Orient`, `CblkPass`, the pass functions `enc_sigpass`, `enc_refpass`, `enc_clnpass`, `dec_sigpass_mqc`, `dec_refpass_mqc`, `dec_clnpass`
- Tests: `tests/phase3_t1.rs`

## Reference behaviour
- "justjp2 decodes its own lossless output with a 0 sample as -1": kihyun1998/justpdf#230 (2026-10-06). The midpoint rule above reproduces it by hand: 0 level-shifts to -128; magnitude 128 becomes significant at bit-plane 7 as 192, and seven zero refinements bring it to 129; -129 + 128 = -1.

## Cross-cutting invariants
**None.** Encoder and decoder must mirror each other pass for pass, but both live here.

## Blast radius
- [mq-coder](mq-coder.md) — the context numbering and initial states are shared with it only through `types::MQC_NUMCTXS` being 19; a context added here needs that constant to follow.
- [tile-pipeline](tile-pipeline.md) — it trusts decoded values to be exact in the reversible path; they are not.
- [tile-body-format](tile-body-format.md) — the stored bit-plane and pass counts are whatever this coder reports.
- [packet-coding](packet-coding.md) — packets carry passes per layer and need real per-pass lengths; without `TERMALL` every `CblkPass.rate` is the final length.
- [wavelet-transform](wavelet-transform.md) — magnitudes must fit 31 bits; `set_data_from_i32` negates the input, which overflows for `i32::MIN`.

## Known holes / open
- Lossless decoding is off by up to one per coefficient before the inverse transforms spread it; the round-trip tests carry tolerances for it (see [tile-pipeline](tile-pipeline.md), [public-api](public-api.md)). Tracked: #1.
- The scan order of two of the three passes is not the stripe order; a standard block would decode wrongly even once packets are read. Needs confirming against T.800.
- `BYPASS` is advertised (changelog, roadmap) and not implemented here; its test passes because both sides ignore the flag. The raw coding it would call exists in [mq-coder](mq-coder.md).
- `roishift` is accepted by `decode_cblk`; no ROI up-shift exists on the encode side.
- The number of bit-planes is derived from the data, with no relation to the precision, guard bits or step exponents that a standard stream uses to signal it.
