# colour-transform

## What it is
The multi-component transform between RGB and a luma-chroma form: the reversible integer transform (RCT) and the irreversible floating-point one (ICT).

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02); its Annex G defines both transforms.

## Design model
Read from the source; the inverse transforms checked against T.800 (11/2015 edition) G.2.2 and G.3.2 and the fixtures, 2026-12-02.
- RCT: `Y = (R + 2G + B) >> 2`, `Cb = B - G`, `Cr = R - G`; inverse `G = Y - ((Cb + Cr) >> 2)`, `R = Cr + G`, `B = Cb + G`, the inverse with wrapping arithmetic so a malformed codestream cannot make it panic. Integer and exactly invertible.
- ICT: a fixed 3×3 matrix in `f64` (`0.299, 0.587, 0.114` for luma, Equations G-9 to G-11) and its inverse (`1.402`, `0.34413`, `0.71414`, `1.772`), the coefficients of Equations G-12 to G-14 as T.800 writes them; G.3.2 says they imply no required precision. OpenJPEG uses the same values (`mct.c — opj_mct_decode_real`).
- Each function works on the shortest of the three slices and touches only the first three components; a fourth component (alpha) passes through untouched.
- The decoder applies the inverse RCT on the 5/3 path and the inverse ICT on the 9/7 path, after the inverse wavelet and before the level shift, when COD's MCT flag is 1 and there are at least three components; with fewer it ignores the flag. G.2 and G.3 require the three to have the same separation on the reference grid and the same bit depth; COD's MCT over components differing in either is `InvalidData` upstream (`j2k::check_colour_transform`, #6, 2026-12-03). A COC can give the three different wavelet transforms; G.2 pairs the RCT with the 5/3 and G.3 the ICT with the 9/7, so the MCT over a mix is `InvalidData` in `tcd::decode_tile` (#11, 2026-12-08). The ICT works on the real-valued output of the inverse 9/7, before rounding. The forward transforms have no caller since `encode` was withdrawn.

## Code
- `src/mct.rs — rct_forward`, `rct_inverse`, `ict_forward`, `ict_inverse`
- Tests: `tests/phase5_mct.rs`

## Reference behaviour
- The inverse RCT reproduces OpenJPEG's output on `rgb_lossless.j2k` and `rgb_layers.j2k`; skipping it turns those tests red (`tests/reference_fixtures.rs`, 2026-12-02).
- The inverse ICT reproduces OpenJPEG's output on `rgb_lossy.j2k` to within 1; skipping it turns that test red (2026-12-02).

## Cross-cutting invariants
**None.**

## Blast radius
- [tile-pipeline](tile-pipeline.md) — the three components must have equal length; [codestream-framing](codestream-framing.md) refuses the transform over components of differing sub-sampling (`check_colour_transform`), so they do.
- [batch-transforms](batch-transforms.md) — it holds a second copy of the RCT formulas.
- [codestream-framing](codestream-framing.md) — the COD MCT flag is the only signal a decoder has that this ran.
- [quantization](quantization.md) — the MCT norm tables there assume these matrices.

## Known holes / open
- With fewer than three components the MCT flag is ignored, not refused; no fixture carries that case.
