# error-model

## What it is
How failure is reported: the `Jp2Error` enum and the `Result` alias, and the line between an error returned and a panic.

## Governing decisions
**None.**

## Design model
Read from the source only.
- `Jp2Error` has seven variants: `Io`, `InvalidMarker`, `InvalidData`, `UnsupportedFeature`, `BufferTooSmall`, `OutOfBounds`, `InvalidState`. It implements `Display`, `Error` and `From<std::io::Error>`, and is `Send + Sync` (`tests/phase0_error.rs`).
- Byte-level reads are checked: `SliceReader` returns an error past the end (see [byte-io](byte-io.md)).
- The decoder answers a codestream it does not read yet with `UnsupportedFeature` and one that breaks T.800 with `InvalidData`; [codestream-framing](codestream-framing.md) draws that line. `InvalidData` also answers a caller's argument the file cannot satisfy: a `reduce` above a tile's decomposition levels (maintainer, 2026-12-02; see [reduced-resolution-decoding](reduced-resolution-decoding.md)), and a `decode_region` rectangle outside the image, as an empty one is too (see [region-decoding](region-decoding.md)). A QCD quantization style that T.800 Tables A.29 and A.30 do not pair with the wavelet transform is `InvalidData`, the 5/3 with style 1 or 2 included (maintainer, 2026-12-02). `OutOfBounds` comes from data that ends early (the bit reader, `SliceReader`).
- Above the byte level, every size and count taken from the input is checked where it is read, against T.800's range or against what holds it (#6; [input-bounded-sizes](../invariant/input-bounded-sizes.md)): a JP2 box length below its header or past its container (`jp2::box_content_len`), SIZ's component count above 16 384, a first tile that ends before the image offset (B-4) and the sample count, summed without overflow (`j2k::check_main_header`), each COD, the main header's and each tile-part's, where it is read (`j2k::check_coding`), a QCC for a component the image lacks or repeated in one header (`j2k::read_qcc_into`), and a tile's packet count above its body's byte count, before any precinct is allocated (`tcd::decode_tile`). `tests/malformed_input.rs` feeds every `.j2k` and `.jp2` fixture to `decode` cut at every length through the header and every 29th byte after, and with each header byte set to 0x00, 0x04, 0xFF and its value XOR 0x80 and every 31st body byte XORed with 0x80, about 25 700 variants: none panics (2026-12-03). Without the box length check four of them panic; the variants first had no 0x04, made no box length below 8, and let that mutation survive.
- Allocation is capped: an image whose components hold more than `j2k::MAX_SAMPLES` = 2^28 samples in total at full resolution is refused with `UnsupportedFeature` in `check_main_header`, before the image's sample buffers or any tile structure is allocated, whatever `reduce` is (maintainer, 2026-12-03). Full resolution, because the precincts and code-blocks of the discarded resolutions are built too. The value, and that the refusal is `UnsupportedFeature` (the codestream is valid; this decoder does not take it), were the maintainer's choice among 2^26, 2^27 and 2^28, shown with what each refuses: 2^28 takes an A3 page scanned at 600 dpi in RGB (7016 × 9921 × 3 = 2.09 × 10^8 samples). A 1-component 2048 × 2048 stream with 4 × 4 code-blocks, the most code-blocks per sample, peaks at 14.0 bytes per sample (`cargo test --release --test allocation_bound -- --nocapture`, `code_blocks_cost_a_bounded_amount_per_sample`, 2026-12-07); at that rate a decode at the cap would take 2^28 × 14 bytes, 3.8 GB. Below the cap, memory grows with the declared image, not with the input: a stream of a few hundred bytes can declare an image just under it.
- Each structure the decoder allocates is bounded by the cap or by the input: the image's sample buffers and each tile-component's (at most the image's), the code-blocks of a precinct band (each holds at least one sample of the tile-component), the precincts (at most one per packet, and a packet takes at least one byte of the body), the tile list (at most 65 535), each tile's body (a copy of its tile-parts), the QCC markers of the main header and of each tile (one entry per QCC read) and the QCD and QCC step sizes (bounded by the segment length). A QCC in every tile-part of 16 384 components allocates 35.4 bytes per added input byte (`cargo test --release --test allocation_bound -- --nocapture`, `tile_part_qcc_markers_allocate_in_proportion_to_the_input`, 2026-12-07).
- The crate contains no `unsafe` (grep over `src/`, 2026-12-02), so a panic is the worst outcome, not memory unsafety.

## Code
- `src/error.rs — Jp2Error`, `Result`
- `src/j2k.rs — MAX_SAMPLES`, `check_main_header`; `src/tcd.rs — decode_tile`; `src/jp2.rs — box_content_len`
- Tests: `tests/phase0_error.rs`, `tests/malformed_input.rs`, `tests/allocation_bound.rs`

## Reference behaviour
**None.**

## Cross-cutting invariants
- [input-bounded-sizes](../invariant/input-bounded-sizes.md) — what each size read from the input is checked against, and what bounds each allocation.

## Blast radius
- [public-api](public-api.md) — `Jp2Error` is re-exported; adding or renaming a variant is a breaking change for callers that match on it.
- [htj2k-stub](htj2k-stub.md) — `ht_decode_cblk` returns `Result<_, String>`, outside this enum.

## Known holes / open
- Time is not bounded the way memory is. A tile's work grows with components × resolutions even where a component is empty in that tile, and a codestream may name 65 535 tiles and 16 384 components; read from the source, not run.
- No fuzzing harness exists; `tests/malformed_input.rs` covers variants of the fixtures, not inputs a fuzzer would find.
- `tests/phase9_j2k.rs` also cuts the tile data of one fixture at every length and patches its header fields, and each gives an error.
