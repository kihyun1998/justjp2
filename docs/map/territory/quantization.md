# quantization

## What it is
Scalar quantization of wavelet coefficients: the step-size representation carried in QCD, forward and inverse quantization of a band, the wavelet and colour-transform norm tables, and the calculation of step sizes from them.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding and OpenJPEG as an example (maintainer, 2026-12-02).

## Design model
Read from the source only. **Nothing in `encode` or `decode` calls this module** (no `use crate::quantize` anywhere in `src/`, 2026-12-02); only `tests/phase6_quantize.rs` does.
- `StepSize` is a 5-bit exponent and an 11-bit mantissa packed into 16 bits, the QCD form.
- `quantize_band` divides by the step and floors the magnitude; `dequantize_band` multiplies back with a half-step added (midpoint reconstruction). Both compute the step as `(1 + mantissa/2048) * 2^(exponent - guard_bits)` in `f64`.
- `no_quantize` shifts every coefficient right by the guard-bit count.
- The norm tables carry a source comment attributing them to OpenJPEG's `dwt.c`, and `encode_stepsize` one attributing it to `opj_dwt_encode_stepsize`. The 5/3 table equals `opj_dwt_norms` in `vendor/openjpeg/src/lib/openjp2/dwt.c` at submodule commit `d33cbecc` (compared 2026-12-02); the 9/7 and MCT tables and `encode_stepsize` were not compared.
- `calc_stepsizes` returns one step per band, coarsest first.

## Code
- `src/quantize.rs — StepSize`, `quantize_band`, `dequantize_band`, `no_quantize`, `calc_stepsizes`, `dwt_getnorm`, `dwt_getnorm_real`, `mct_getnorm`, `mct_getnorm_real`, `encode_stepsize`
- `src/types.rs — QuantStyle` (used by nothing in `src/`)
- Tests: `tests/phase6_quantize.rs`

## Reference behaviour
- 5/3 norm table: `vendor/openjpeg/src/lib/openjp2/dwt.c — opj_dwt_norms` at `d33cbecc`, equal value for value.

## Cross-cutting invariants
**None.**

## Blast radius
- [tile-pipeline](tile-pipeline.md) — the irreversible path has no quantization stage: it rounds 9/7 coefficients to integers and codes them. "Lossy" output is therefore neither smaller by design nor controlled by any quality setting.
- [codestream-framing](codestream-framing.md) — the QCD it writes holds placeholder steps (`build_qcd`), and the one it reads is ignored; a standard decoder would apply those placeholders.
- [block-coding](block-coding.md) — in a standard stream the bit-plane count of a block is bounded by exponent and guard bits from QCD; the coder derives it from the data instead.
- [wavelet-transform](wavelet-transform.md), [colour-transform](colour-transform.md) — the norms are properties of those exact filters.

## Known holes / open
- Not wired in. A conforming irreversible path needs it on both sides; a conforming reversible path needs its exponents and guard bits in QCD. Tracked: #1.
- `no_quantize` discards low bits, which would make the reversible path lossy if it were ever called as written. What it was meant to do is not recorded.
- Derived quantization (QCD style 1) is not built: `calc_stepsizes` always produces explicit steps.
- `calc_stepsizes(0, ..)` underflows `3 * num_res - 2`.
