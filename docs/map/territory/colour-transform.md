# colour-transform

## What it is
The multi-component transform between RGB and a luma-chroma form: the reversible integer transform (RCT) and the irreversible floating-point one (ICT).

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02); its Annex G defines both transforms.

## Design model
Read from the source only.
- RCT: `Y = (R + 2G + B) >> 2`, `Cb = B - G`, `Cr = R - G`; inverse `G = Y - ((Cb + Cr) >> 2)`, `R = Cr + G`, `B = Cb + G`. Integer and exactly invertible.
- ICT: a fixed 3×3 matrix in `f32` (`0.299, 0.587, 0.114` for luma) and its inverse (`1.402`, `0.34413`, `0.71414`, `1.772`).
- Each function works on the shortest of the three slices and touches only the first three components; a fourth component (alpha) passes through untouched.
- The pipeline applies it after the level shift and before the wavelet, and chooses RCT or ICT from the reversible flag. The public `encode` turns it on for any image with three or more components, whatever those components mean.

## Code
- `src/mct.rs — rct_forward`, `rct_inverse`, `ict_forward`, `ict_inverse`
- Tests: `tests/phase5_mct.rs`

## Reference behaviour
**None.**

## Cross-cutting invariants
**None.**

## Blast radius
- [tile-pipeline](tile-pipeline.md) — it rounds the ICT result to `i32` before the wavelet; the three components must have equal length, which only holds without sub-sampling.
- [batch-transforms](batch-transforms.md) — it holds a second copy of the RCT formulas.
- [codestream-framing](codestream-framing.md) — the COD MCT flag is the only signal a decoder has that this ran.
- [jp2-container](jp2-container.md) — it declares sRGB for three or more components, which is only true if the input was RGB.
- [quantization](quantization.md) — the MCT norm tables there assume these matrices.

## Known holes / open
- `encode` cannot be told that a three-component image is not RGB; the transform is applied regardless.
- The ICT coefficients are written to five decimals; whether they match the standard's values to the precision a bit-exact comparison needs was not checked.
