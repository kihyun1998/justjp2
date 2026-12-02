# reference-comparison

## What it is
How this codec is checked against the outside world: the reference files under `tests/fixtures/`, the tests that read them, and the vendored OpenJPEG source tree. It is the only place the repo meets a codestream it did not write itself.

## Governing decisions
**None.** `docs/agents/thegraph.md` records ITU-T T.800 as binding and OpenJPEG's source tree as an example (maintainer, 2026-12-02).

## Design model
Read from the source and run, 2026-12-02. Tracked: #2, #3.
- Nine fixtures, made by OpenJPEG 2.5.4 built from `vendor/openjpeg` from three source images that `tests/fixtures/gen_sources.py` writes: the six `.j2k` files of #2, and from #3 `gray_layers.j2k` and `rgb_layers.j2k` (several code-blocks per sub-band, three layers) and `gray_lossless.jp2`. `tests/fixtures/README.md` holds the tool, its build, the exact command for each file and what each fixture covers; running its commands reproduced the fifteen files of #2 byte for byte (2026-12-02). The three of #3 were made with a rebuild from the same commands; their reference outputs equal their sources sample for sample.
- Each fixture has a reference output beside it, the PGM or PPM that `opj_decompress` wrote for it. The test reads those 8-bit binary PNM files with a parser of its own, so no dependency is added.
- `tests/reference_fixtures.rs` decodes each fixture with `justjp2::decode` and compares every sample, and the image's and each component's size, precision and signedness, with the reference output: exactly for the reversible fixtures, within 1 for the irreversible ones. The reversible single-tile ones run and pass: `gray_lossless`, `gray_lossless_jp2`, `rgb_lossless`, `multi_res`, `gray_layers`, `rgb_layers`. The irreversible and multi-tile ones are `#[ignore]`d with the child issue that is to enable them (#4, #5); `unsupported_fixtures_are_refused` checks that, until then, they are refused with `UnsupportedFeature` (`cargo test --test reference_fixtures`, 2026-12-02).
- `reversible_references_equal_their_sources` runs on every `cargo test`: for each reversible fixture the reference output equals its source image, sample for sample, so an exact match with the reference is also an exact match with the source. It goes through the same comparison as the decoding tests; flipping one sample of `multi_res.pgm` and dropping the component offset from the comparison each turn it red (2026-12-02).
- `tests/phase11_compat.rs` parses the main headers of the same fixtures through `j2k::j2k_read_header` and asserts their size, tiling, transform and decomposition count.
- `tests/phase9_j2k.rs` and `tests/phase12_roi.rs` work on these fixtures too: header fields patched one at a time, the tile data cut at every length, regions cropped. The module tests check against T.800's own examples and tables where it gives them (`tests/phase1_tgt.rs`, `tests/phase3_t1.rs`, `tests/phase4_dwt.rs`, `tests/phase7_t2.rs`, `tests/phase8_tcd.rs`). The remaining round trips through this crate's own coders (`tests/phase2_mqc.rs`, `tests/phase3_t1.rs`, `tests/phase4_dwt.rs`) carry no error tolerance, and cannot detect a deviation both sides share.
- `vendor/openjpeg` is a git submodule at `d33cbecc` (described as `v2.5.4-7`). No `build.rs` exists and no test links or runs it. The fixtures were made with a build of it outside the repository; nothing in the repository builds it. `.gitignore` lists `vendor/openjpeg/build/`.
- `Cargo.toml` excludes `vendor/` and `tests/fixtures/` from the published package.

The bound of 1 for irreversible fixtures is a judgement, made by the worker on #2 (2026-12-02) and left to #4 to confirm. It was decided on this: OpenJPEG computes the 9/7 inverse in 32-bit `float` (`vendor/openjpeg/src/lib/openjp2/dwt.c — opj_dwt_decode_real`) and rounds each sample with `opj_lrintf` (`tcd.c`), so a decoder that reconstructs the same real values in other precision or order can round a sample near a half to the other integer. A difference of 2 or more means a different reconstruction, not rounding. Not consulted: the tolerances ISO/IEC 15444-4 (ITU-T T.803) sets for its conformance codestreams.

## Code
- `tests/reference_fixtures.rs — read_pnm`, `image_from_pnm`, `assert_matches`, `assert_decodes_to`, `reversible_references_equal_their_sources`, one test per fixture
- `tests/common/mod.rs — fixture`, the loader the fixture tests share
- `tests/phase11_compat.rs`, the five `compat_*` tests
- `tests/fixtures/` — `README.md`, `gen_sources.py`, the three `src_*` sources, the nine fixtures and their reference outputs
- `.gitmodules`, `vendor/openjpeg`

## Reference behaviour
- Measured outside this repo, 2026-10-06, on kihyun1998/justpdf#230: files made by Pillow 12 / OpenJPEG (16×16 to 512×512; RGB, RGBA, 16-bit grey; reversible and irreversible; `.jp2` and `.j2k`) all fail in 0.1.0 and 0.1.1 with `InvalidData("encoded tile header truncated")`, and MuPDF 1.28.2 decodes them; a 16×16 image encoded here decodes in MuPDF/OpenJPEG as flat grey 128. Tracked: #1.
- Measured here, 2026-12-02, at `4816552`: every fixture of #2 failed `justjp2::decode` with the same error. OpenJPEG's own decoder returns the sources of the reversible fixtures exactly; for the irreversible ones its output differs from the source by up to 146 (grey) and 81 (RGB) at a 4:1 rate.
- Measured with #3, 2026-12-02: every reversible single-tile fixture decodes to OpenJPEG's output sample for sample.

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
- What the fixtures cover is listed in `tests/fixtures/README.md`. Not covered yet: reduced-resolution references, other progression orders, precincts, code-block style flags, sub-sampling, offsets, bit depths other than 8, signed samples, and a packet header ending in `0xFF`. Each child issue of #1 adds the fixtures it needs.
- The other direction, a file written by `justjp2::encode` decoded by a reference decoder, has no test: `encode` returns `UnsupportedFeature` until a conforming encoder exists (maintainer, 2026-12-02).
- The irreversible fixtures depend on the floating point of the build that made them; whether another build of the same commit writes the same files was not checked.
- `roadmap.md` Step 11.2 describes the header test as verifying "the same output for the same input as openjpeg" and marks it done; it parses headers.
