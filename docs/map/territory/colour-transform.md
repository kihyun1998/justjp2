# colour-transform

## What it is
The multi-component transform between RGB and a luma-chroma form: the reversible integer transform (RCT) and the irreversible floating-point one (ICT).

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02); its Annex G defines both transforms.

## Design model
Read from the source only.
- RCT: `Y = (R + 2G + B) >> 2`, `Cb = B - G`, `Cr = R - G`; inverse `G = Y - ((Cb + Cr) >> 2)`, `R = Cr + G`, `B = Cb + G`, the inverse with wrapping arithmetic so a malformed codestream cannot make it panic. Integer and exactly invertible.
- ICT: a fixed 3×3 matrix in `f32` (`0.299, 0.587, 0.114` for luma) and its inverse (`1.402`, `0.34413`, `0.71414`, `1.772`).
- Each function works on the shortest of the three slices and touches only the first three components; a fourth component (alpha) passes through untouched.
- The decoder applies the inverse RCT after the inverse wavelet and before the level shift, when COD's MCT flag is 1 and there are at least three components; with fewer it ignores the flag. ICT has no caller (irreversible decoding is #4), and the forward transforms have none since `encode` was withdrawn.

## Code
- `src/mct.rs — rct_forward`, `rct_inverse`, `ict_forward`, `ict_inverse`
- Tests: `tests/phase5_mct.rs`

## Reference behaviour
- The inverse RCT reproduces OpenJPEG's output on `rgb_lossless.j2k` and `rgb_layers.j2k`; skipping it turns those tests red (`tests/reference_fixtures.rs`, 2026-12-02).

## Cross-cutting invariants
**None.**

## Blast radius
- [tile-pipeline](tile-pipeline.md) — the three components must have equal length, which only holds without sub-sampling.
- [batch-transforms](batch-transforms.md) — it holds a second copy of the RCT formulas.
- [codestream-framing](codestream-framing.md) — the COD MCT flag is the only signal a decoder has that this ran.
- [quantization](quantization.md) — the MCT norm tables there assume these matrices.

## Known holes / open
- The ICT coefficients are written to five decimals; whether they match the standard's values to the precision a bit-exact comparison needs was not checked.
