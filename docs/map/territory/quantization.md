# quantization

## What it is
Scalar quantization of wavelet coefficients: the step-size representation carried in QCD, the step a sub-band gets from it, derived quantization, the reconstruction of irreversible coefficients, the forward quantization, the wavelet and colour-transform norm tables, and the calculation of step sizes from them.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding and OpenJPEG as an example (maintainer, 2026-12-02).

## Design model
Decoder side checked against T.800 (11/2015 edition) E.1 and the fixtures, 2026-12-02; the encoder side read from the source only.
- `StepSize` is a 5-bit exponent and an 11-bit mantissa packed into 16 bits, the QCD form. `StepSize::delta(rb)` is Δb = 2^(Rb − εb)·(1 + μb/2^11) (E-3), and `nominal_range(precision, orient)` is Rb = RI + log2(gain_b), the gain being 0 for LL, 1 for HL and LH, 2 for HH (E-4, Table E.1).
- `derive_step_sizes(ll, NL)` gives every sub-band's step under derived quantization (QCD style 1), in QCD order: εb = εo − NL + nb, μb = μo (E-5). It returns `None` when an exponent would fall below 0; `j2k` turns that into `InvalidData`. OpenJPEG clamps such an exponent to 0 instead (`j2k.c`); T.800 gives a negative exponent no meaning.
- `dequantize_band(doubled, Δb, out)` writes `doubled · Δb/2`, where `doubled` is what `T1::decode_cblk_doubled` leaves: 2|q| + 2^(Mb − Nb) with q's sign, or 0. That is E-6 with r = 1/2, for coefficients fully decoded or not, which is what OpenJPEG does (`t1.c`: the decoded value times `0.5f * band->stepsize`) and what T.803 A.1.7 suggests for conformance testing.
- Each component has its own steps and guard bits, from its QCC or QCD as A.6.5's precedence picks (see [codestream-framing](codestream-framing.md)); QCC is read since #6 (maintainer, 2026-12-03). The quantization style is checked against that component's transform, which a COC may set apart from the COD's (#11).
- The tile decoder (see [tile-pipeline](tile-pipeline.md)) is the only caller in `src/`: per sub-band it takes Δb from the band's `StepSize` and the component's precision, and dequantizes the band's rows of the code-block buffer into the buffer the inverse 9/7 reads.
- OpenJPEG's decoder computes Δb without the sub-band gain for the 9/7 transform and scales the high-pass output of each 1D inverse by `two_invK = 1.625732422f` instead of 1/K (`tcd.c`; `dwt.c — opj_v8dwt_decode`, `BUG_WEIRD_TWO_INVK`, which calls the value "historic"). Were that 2/K, it would be the gain's factor of 2 for HL and LH and 4 for HH and the two reconstructions would agree; it is not: 2/K = 1.6257861, a relative difference of 3.3e-5 per high-pass pass. This crate follows T.800: gain in Rb, 1/K in the transform, so its output differs from OpenJPEG's by that constant's effect (measured in [reference-comparison](reference-comparison.md)).
- Encoder side, not called by anything in `src/`: `quantize_band` divides by `(1 + μ/2048)·2^(ε − G)` and floors the magnitude, which is not the E-3 step; `no_quantize` shifts every coefficient right by the guard-bit count; `calc_stepsizes` returns one step per band, coarsest first.
- The norm tables carry a source comment attributing them to OpenJPEG's `dwt.c`, and `encode_stepsize` one attributing it to `opj_dwt_encode_stepsize`. The 5/3 table equals `opj_dwt_norms` in `vendor/openjpeg/src/lib/openjp2/dwt.c` at submodule commit `d33cbecc` (compared 2026-12-02); the 9/7 and MCT tables and `encode_stepsize` were not compared.

## Code
- `src/quantize.rs — StepSize`, `StepSize::delta`, `nominal_range`, `derive_step_sizes`, `dequantize_band`, `quantize_band`, `no_quantize`, `calc_stepsizes`, `dwt_getnorm`, `dwt_getnorm_real`, `mct_getnorm`, `mct_getnorm_real`, `encode_stepsize`
- `src/types.rs — QuantStyle` (used by nothing in `src/`)
- Tests: `tests/phase6_quantize.rs`

## Reference behaviour
- `tests/phase6_quantize.rs` checks Δb, the derived exponents and the reconstruction against values worked by hand from E-3, E-5 and E-6; changing the sign of Rb − εb, the mantissa divisor, the derived exponent or the half-step each turns them red (2026-12-02).
- The irreversible fixtures decode to within 1 of OpenJPEG's output (`tests/reference_fixtures.rs`); dropping the gain of HL and LH, or of HH, or reconstructing from the halved value, turns them red (2026-12-02).
- A QCD of style 1 carrying only the LL step decodes to the same samples as a style-2 QCD carrying the E-5 steps (`tests/phase9_j2k.rs — derived_quantization_decodes_as_its_expounded_equivalent`).
- 5/3 norm table: `vendor/openjpeg/src/lib/openjp2/dwt.c — opj_dwt_norms` at `d33cbecc`, equal value for value.

## Cross-cutting invariants
**None.**

## Blast radius
- [tile-pipeline](tile-pipeline.md) — it calls `delta`, `nominal_range` and `dequantize_band` between the block decoder and the inverse 9/7; the reversible path uses QCD only for Mb.
- [codestream-framing](codestream-framing.md) — QCD and QCC are read there and turned, per component, into one `StepSize` per sub-band, derived ones through `derive_step_sizes`.
- [block-coding](block-coding.md) — a block's bit-plane count is Mb − P, Mb = G + εb − 1 (E-2); the irreversible path dequantizes the doubled value it returns.
- [wavelet-transform](wavelet-transform.md) — Δb includes the sub-band gain because the inverse 9/7 scales by K and 1/K as F-7 does; a transform normalised another way needs another Rb. The norm tables are properties of those exact filters.
- [colour-transform](colour-transform.md) — the MCT norm tables assume its matrices.

## Known holes / open
- `quantize_band`'s step is not E-3's; nothing calls it, and a conforming encoder would need E-3 and E-9.
- `no_quantize` discards low bits, which would make the reversible path lossy if it were ever called as written; the reversible decoder does not call it. What it was meant to do is not recorded.
- Derived quantization is not produced by `calc_stepsizes`, which always gives explicit steps.
- `calc_stepsizes(0, ..)` underflows `3 * num_res - 2`.
