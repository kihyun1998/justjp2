# reference-comparison

## What it is
How this codec is checked against the outside world: the reference files under `tests/fixtures/`, the tests that read them, and the vendored OpenJPEG source tree. It is the only place the repo meets a codestream it did not write itself.

## Governing decisions
**None.** `docs/agents/thegraph.md` records ITU-T T.800 as binding and OpenJPEG's source tree as an example (maintainer, 2026-12-02).

## Design model
Read from the source and run, 2026-12-02. Tracked: #2.
- Six `.j2k` fixtures, made by OpenJPEG 2.5.4 built from `vendor/openjpeg` from three source images that `tests/fixtures/gen_sources.py` writes. `tests/fixtures/README.md` holds the tool, its build, the exact command for each file and what each fixture covers; running its commands reproduced all fifteen files byte for byte (2026-12-02).
- Each fixture has a reference output beside it, the PGM or PPM that `opj_decompress` wrote for it. The test reads those 8-bit binary PNM files with a parser of its own, so no dependency is added.
- `tests/reference_fixtures.rs` decodes each fixture with `justjp2::decode` and compares every sample, and the image's and each component's size, precision and signedness, with the reference output: exactly for the reversible fixtures, within 1 for the irreversible ones. Every decoding test is `#[ignore]`d with the child issue that is to enable it, and each fails today with `InvalidData("encoded tile header truncated")`, the defect of #1 (`cargo test --test reference_fixtures -- --ignored`, 2026-12-02).
- `reversible_references_equal_their_sources` runs on every `cargo test`: for each reversible fixture the reference output equals its source image, sample for sample, so an exact match with the reference is also an exact match with the source. It goes through the same comparison as the decoding tests, which keeps that comparison exercised while they are ignored; flipping one sample of `multi_res.pgm` and dropping the component offset from the comparison each turn it red (2026-12-02).
- `tests/phase11_compat.rs` parses the main headers of the same fixtures through `j2k::j2k_read_header` and asserts their size, tiling, transform and decomposition count.
- Every other test in `tests/` is a round trip through this crate's own encoder and decoder, several with an error tolerance. A round trip cannot detect a deviation both sides share.
- `vendor/openjpeg` is a git submodule at `d33cbecc` (described as `v2.5.4-7`). No `build.rs` exists and no test links or runs it. The fixtures were made with a build of it outside the repository; nothing in the repository builds it. `.gitignore` lists `vendor/openjpeg/build/`.
- `Cargo.toml` excludes `vendor/` and `tests/fixtures/` from the published package.

The bound of 1 for irreversible fixtures is a judgement, made by the worker on #2 (2026-12-02) and left to #4 to confirm. It was decided on this: OpenJPEG computes the 9/7 inverse in 32-bit `float` (`vendor/openjpeg/src/lib/openjp2/dwt.c — opj_dwt_decode_real`) and rounds each sample with `opj_lrintf` (`tcd.c`), so a decoder that reconstructs the same real values in other precision or order can round a sample near a half to the other integer. A difference of 2 or more means a different reconstruction, not rounding. Not consulted: the tolerances ISO/IEC 15444-4 (ITU-T T.803) sets for its conformance codestreams.

## Code
- `tests/reference_fixtures.rs — read_pnm`, `image_from_pnm`, `assert_matches`, `assert_decodes_to`, `reversible_references_equal_their_sources`, one test per fixture
- `tests/phase11_compat.rs — load_fixture`, the five `compat_*` tests
- `tests/fixtures/` — `README.md`, `gen_sources.py`, the three `src_*` sources, the six `.j2k` fixtures and their reference outputs
- `.gitmodules`, `vendor/openjpeg`

## Reference behaviour
- Measured outside this repo, 2026-10-06, on kihyun1998/justpdf#230: files made by Pillow 12 / OpenJPEG (16×16 to 512×512; RGB, RGBA, 16-bit grey; reversible and irreversible; `.jp2` and `.j2k`) all fail in 0.1.0 and 0.1.1 with `InvalidData("encoded tile header truncated")`, and MuPDF 1.28.2 decodes them; a 16×16 image encoded here decodes in MuPDF/OpenJPEG as flat grey 128. Tracked: #1.
- Measured here, 2026-12-02: every fixture under `tests/fixtures/` fails `justjp2::decode` with the same error. OpenJPEG's own decoder returns the sources of the reversible fixtures exactly; for the irreversible ones its output differs from the source by up to 146 (grey) and 81 (RGB) at a 4:1 rate.

## Cross-cutting invariants
**None.**

## Blast radius
- [tile-body-format](tile-body-format.md) — the ignored decoding tests go green as standard tile bodies are read; until then only the header tests and the reference-against-source check run.
- [codestream-framing](codestream-framing.md) — the header tests exercise it.
- [block-coding](block-coding.md), [mq-coder](mq-coder.md), [wavelet-transform](wavelet-transform.md), [quantization](quantization.md) — the decoding tests are the first that can catch a deviation in these that this crate's encoder shares.
- [tiling](tiling.md) — `multi_tile.j2k` has partial right and bottom tiles.
- [crate-packaging](crate-packaging.md) — `tests/phase11_compat.rs` and `tests/reference_fixtures.rs` ship in the package without the fixtures they read.
- [ci](ci.md) — CI checks out without submodules; the fixtures and their references are committed, so no test needs `vendor/openjpeg`.

## Known holes / open
- What the fixtures cover is listed in `tests/fixtures/README.md`. Not covered yet: `.jp2`, reduced-resolution references, other progression orders, precincts, several layers, code-block style flags, sub-sampling, offsets, bit depths other than 8 and signed samples. Each child issue of #1 adds the fixtures it needs.
- `multi_res.j2k` is single-tile, reversible, LRCP and default precincts, so it is within #3's scope as well; its test is marked for #5.
- The other direction, a file written by `justjp2::encode` decoded by a reference decoder, has no test; `encode` is to return `UnsupportedFeature` until a conforming encoder exists (maintainer, 2026-12-02). Tracked: #3.
- The irreversible fixtures depend on the floating point of the build that made them; whether another build of the same commit writes the same files was not checked.
- `roadmap.md` Step 11.2 describes the header test as verifying "the same output for the same input as openjpeg" and marks it done; it parses headers.
