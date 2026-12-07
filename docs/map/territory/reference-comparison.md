# reference-comparison

## What it is
How this codec is checked against the outside world: the reference files under `tests/fixtures/`, the tests that read them, and the vendored OpenJPEG source tree. It is the only place the repo meets a codestream it did not write itself.

## Governing decisions
**None.** `docs/agents/thegraph.md` records ITU-T T.800 as binding and OpenJPEG's source tree as an example (maintainer, 2026-12-02).

## Design model
Read from the source and run, 2026-12-02. Tracked: #2, #3, #4, #5.
- Twenty-six fixtures, made by OpenJPEG 2.5.4 built from `vendor/openjpeg` from three source images that `tests/fixtures/gen_sources.py` writes: the six `.j2k` files of #2; from #3 `gray_layers.j2k` and `rgb_layers.j2k` (several code-blocks per sub-band, three layers) and `gray_lossless.jp2`; from #5 one per progression order other than LRCP, with tiles and precincts, `sop_eph`, `tile_parts`, `tile_odd`, one per code-block style flag and one with all six, `tile_lossy`, `tile_odd_lossy`, and `tile_override`, which `tests/fixtures/gen_tile_override.py` splices from two encodings since `opj_compress` writes no tile-part COD or QCD. `tests/fixtures/README.md` holds the tool, its build, the exact command for each file and what each fixture covers. With #5, a rebuild from the README's commands reproduced every committed fixture and reference output byte for byte, the older ones included (2026-12-02).
- Eight reduced-resolution reference outputs, written by `opj_decompress -r`, for `multi_res` (1, 3), `tile_odd` (1, 2), `rgb_lossless`, `gray_lossless` (shared by the JP2), `rgb_lossy` and `tile_lossy` (each at 1).
- Each fixture has a reference output beside it, the PGM or PPM that `opj_decompress` wrote for it. The test reads those 8-bit binary PNM files with a parser of its own, so no dependency is added.
- `tests/reference_fixtures.rs` decodes each fixture with `justjp2::decode` and compares every sample, and the image's and each component's size, precision and signedness, with the reference output: exactly for the reversible fixtures; for the irreversible ones within `IRREVERSIBLE_BOUND` (1) of the reference at every sample, with at most `IRREVERSIBLE_DIFFERING_SHARE` (1 %) of a component's samples differing at all. Every fixture's test runs and passes, `multi_tile` included, and the reduced decodes are compared the same way through `decode_with_reduce` (`cargo test --test reference_fixtures`, 2026-12-02).
- `reversible_references_equal_their_sources` runs on every `cargo test`: for each reversible fixture the full-resolution reference output equals its source image, sample for sample, so an exact match with the reference is also an exact match with the source. It goes through the same comparison as the decoding tests; flipping one sample of `multi_res.pgm` and dropping the component offset from the comparison each turn it red (2026-12-02).
- With #6, seven more fixtures, written by `tests/fixtures/gen_components.c` (C, built against the same OpenJPEG sources) since `opj_compress` cannot write sub-sampled components at their B-1 positions: `sub_420`, `sub_420_lossy`, three `sub_offset_*` (one per position-led order), `offset_gray` and `depths`. Their references are PGX files, one per component, written by the same program decoding each fixture through the OpenJPEG library, since `opj_decompress` converts a three-component image whose second component is sub-sampled from sYCC to RGB before writing it. `assert_matches_pgx` compares each component's samples, precision and signedness with its PGX file and its position and size with values worked by hand from B-1 and B-14. Each reversible reference equals the generator's source samples (checked against `gen_components.c — sample` in Python, 2026-12-03), and two runs of the generator write the same files. OpenJPEG's encoder reads a sub-sampled component with a stride of `ceil((x1 − x0) / dx)` (`j2k.c — opj_get_tile_dimensions`), wider than B-1 when the image offset is not a multiple of `dx`; with buffers sized by B-1 it read past them, wrote a different file each run and mis-registered every row after the first, so the generator sizes them at OpenJPEG's stride.
- `tests/phase11_compat.rs` parses the main headers of the same fixtures through `j2k::j2k_read_header` and asserts their size, tiling, transform and decomposition count.
- `tests/phase9_j2k.rs` and `tests/phase12_roi.rs` work on these fixtures too: header fields patched one at a time, the tile data cut at every length, regions cropped. The module tests check against T.800's own examples and tables where it gives them (`tests/phase1_tgt.rs`, `tests/phase3_t1.rs`, `tests/phase4_dwt.rs`, `tests/phase7_t2.rs`, `tests/phase8_tcd.rs`). The remaining round trips through this crate's own coders (`tests/phase2_mqc.rs`, `tests/phase3_t1.rs`, `tests/phase4_dwt.rs`) carry no error tolerance, and cannot detect a deviation both sides share.
- `vendor/openjpeg` is a git submodule at `d33cbecc` (described as `v2.5.4-7`). No `build.rs` exists and no test links or runs it. The fixtures were made with a build of it outside the repository; nothing in the repository builds it. `.gitignore` lists `vendor/openjpeg/build/`.
- `Cargo.toml` excludes `vendor/` and `tests/fixtures/` from the published package.

How the irreversible bound was chosen. The bound of 1 was a judgement of the worker on #2 (2026-12-02), left to #4 to confirm; #4 confirmed it on measurement (2026-12-02) and added the share. It rests on this:
- This crate computes T.800's reconstruction in `f64`. OpenJPEG computes dequantization, the 9/7 inverse and the ICT in 32-bit `float` (`vendor/openjpeg/src/lib/openjp2/t1.c`, `dwt.c — opj_dwt_decode_real`, `mct.c`), rounds each sample with `opj_lrintf` (`tcd.c — opj_tcd_dc_level_shift_decode`, which calls `lrintf` under GCC, `opj_includes.h`), and scales the 9/7 high band by `two_invK = 1.625732422f` where T.800's convention needs exactly 2/K = 1.6257861 (see [quantization](quantization.md)). That constant, not float error, is what separates the two outputs on the fixtures: with OpenJPEG's constant put in place of 1/K, both irreversible fixtures match OpenJPEG sample for sample at bound 0 (lens and the proving agent at #4's review, 2026-12-02).
- Measured: with the bound set to 0, `gray_lossy` has 1 of 667 samples off, by 1, at (25, 16), where this crate's value before rounding is −115.4995; `rgb_lossy` has components 0 and 1 exact and 1 of 667 samples of component 2 off, by 1, at (14, 16), value −7.4997. Both lie within 0.0005 of a half, where the constant's small effect tips the rounding.
- The effect grows with the sample range. At #4's review, streams made by Pillow 10.3.0 (OpenJPEG 2.5.2) decoded within 1 of OpenJPEG at 8 bits, but 16-bit streams differed by up to 3 on up to 63 % of samples; with OpenJPEG's constant they fell within 1 on at most 0.94 % (bug reviewer and proving agent, 2026-12-02). The claim "within 1 of OpenJPEG" is therefore made only for the 8-bit reference fixtures (maintainer, 2026-12-02); the decoder's promise is T.800's reconstruction.
- The bound alone does not tell rounding from truncation, since either moves a sample by at most 1: truncating instead of rounding passes a bound of 1 and makes 333 of 667 samples of `gray_lossy` differ. The share of 1 % catches that and leaves room above the measured 0.15 % for the constant's effect on another 8-bit image or another build's float rounding; it is a judgement made with #4 on those two counts, kept by the maintainer (2026-12-02).
- ITU-T T.803 (02/2024) was read: it sets a peak error and an MSE per test codestream of its own, against its own reference images (Tables C.1 to C.7, error metrics in B.2.4 and B.2.5), and suggests r = 1/2 for conformance testing (A.1.7). For a full decode of an 8-bit irreversible codestream the smallest peak it allows is 2 (`p0_05.j2k`, Class 1, Table C.6). It gives no number for these fixtures; a bound of 1 against a reference decoder is stricter than what it accepts against its own references.
- A bound of 0 would bind the decoder to one reference build's float rounding, which #4 leaves out of scope.

## Code
- `tests/reference_fixtures.rs — read_pnm`, `image_from_pnm`, `assert_matches`, `assert_decodes_to`, `reversible_references_equal_their_sources`, `read_pgx`, `assert_matches_pgx`, `assert_samples` (the sample comparison both share), one test per fixture
- `tests/malformed_input.rs` — every fixture, truncated and corrupted, fed to `decode` (see [error-model](error-model.md))
- `tests/common/mod.rs — fixtures_dir`, `fixture`, the folder and the loader the fixture tests share
- `tests/phase11_compat.rs`, the five `compat_*` tests
- `tests/fixtures/` — `README.md`, `gen_sources.py`, `gen_tile_override.py`, `gen_components.c`, the three `src_*` sources, the fixtures and their reference outputs
- `.gitmodules`, `vendor/openjpeg`

## Reference behaviour
- Measured outside this repo, 2026-10-06, on kihyun1998/justpdf#230: files made by Pillow 12 / OpenJPEG (16×16 to 512×512; RGB, RGBA, 16-bit grey; reversible and irreversible; `.jp2` and `.j2k`) all fail in 0.1.0 and 0.1.1 with `InvalidData("encoded tile header truncated")`, and MuPDF 1.28.2 decodes them; a 16×16 image encoded here decodes in MuPDF/OpenJPEG as flat grey 128. Tracked: #1.
- Measured here, 2026-12-02, at `4816552`: every fixture of #2 failed `justjp2::decode` with the same error. OpenJPEG's own decoder returns the sources of the reversible fixtures exactly; for the irreversible ones its output differs from the source by up to 146 (grey) and 81 (RGB) at a 4:1 rate.
- Measured with #3, 2026-12-02: every reversible single-tile fixture decodes to OpenJPEG's output sample for sample.
- Measured with #4, 2026-12-02: both irreversible fixtures decode to within 1 of OpenJPEG's output, one sample in 667 differing in one component of each.
- Measured with #5, 2026-12-02: `tile_lossy.j2k` at full resolution and at reduce 1, and `rgb_lossy.j2k` at reduce 1, equal OpenJPEG's output at every sample; `tile_override.j2k` has 1 of 2745 samples off, by 1, at (41, 21), inside a tile coded with the 9/7 transform; `tile_odd_lossy.j2k` has 3 of 2745 off, by 1. All are 8-bit.

## Cross-cutting invariants
**None.**

## Blast radius
- [tile-body-format](tile-body-format.md) — the decoding tests are what show a packet misread.
- [codestream-framing](codestream-framing.md) — the header tests exercise it.
- [block-coding](block-coding.md), [mq-coder](mq-coder.md), [wavelet-transform](wavelet-transform.md), [quantization](quantization.md) — the decoding tests are the first that can catch a deviation in these that this crate's encoder shares.
- [tiling](tiling.md) — `multi_tile.j2k` has partial right and bottom tiles.
- [crate-packaging](crate-packaging.md) — `tests/phase11_compat.rs` and `tests/reference_fixtures.rs` ship in the package without the fixtures they read.
- [ci](ci.md) — CI checks out without submodules; the fixtures and their references are committed, so no test needs `vendor/openjpeg`.

## Known holes / open
- What the fixtures cover is listed in `tests/fixtures/README.md`. Not covered yet: POC, irreversible bit depths other than 8, and a packet header ending in `0xFF`. Each child issue of #1 adds the fixtures it needs.
- `assert_matches_pgx` accepts a reference a column or a row larger than the decoded component only at a reduced resolution and only as zeros; [reduced-resolution-decoding](reduced-resolution-decoding.md) says where OpenJPEG makes them.
- The other direction, a file written by `justjp2::encode` decoded by a reference decoder, has no test: `encode` returns `UnsupportedFeature` until a conforming encoder exists (maintainer, 2026-12-02).
- The irreversible fixtures depend on the floating point of the build that made them; whether another build of the same commit writes the same files was not checked.
- The irreversible fixtures cover two sizes (29×23, 61×45), two and three resolutions, tiles at origins 0, 19, 23, 32, 38 and 46, 8-bit unsigned samples and expounded quantization. Derived quantization is checked only by patching `gray_lossy.j2k` (`tests/phase9_j2k.rs`), against this crate's own expounded decoding.
- `roadmap.md` Step 11.2 describes the header test as verifying "the same output for the same input as openjpeg" and marks it done; it parses headers.
