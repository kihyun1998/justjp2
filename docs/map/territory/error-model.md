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
- Above the byte level, some sizes taken from the input are still used unchecked, so a malformed file can panic or exhaust memory instead of returning an error. The sites are under *Known holes / open*.
- The crate contains no `unsafe` (grep over `src/`, 2026-12-02), so a panic is the worst outcome, not memory unsafety.

## Code
- `src/error.rs — Jp2Error`, `Result`
- Tests: `tests/phase0_error.rs`

## Reference behaviour
**None.**

## Cross-cutting invariants
**None.**

## Blast radius
- [public-api](public-api.md) — `Jp2Error` is re-exported; adding or renaming a variant is a breaking change for callers that match on it.
- [htj2k-stub](htj2k-stub.md) — `ht_decode_cblk` returns `Result<_, String>`, outside this enum.

## Known holes / open
Unbounded or unchecked outside input, read from the source and not run (Tracked: #6):
- `j2k::j2k_decode_with_reduce` allocates `width * height` `i32` per image component from SIZ before reading any tile; per tile, `tcd::decode_code_blocks` allocates the tile-component's count and on the irreversible path `tcd::dequantize` the same count of `f64` again. Each product is checked for overflow but not capped, so a large declared image exhausts memory before any packet is read. The tile count is capped at 65 535, and each tile's bodies are copied once. `t2::PrecinctBand::new` allocates one `CodeBlock` per code-block of a precinct band, up to `2^15 / 4` across and down.
- `tcd::build_resolution` allocates every precinct of every resolution before `tcd::read_packets` compares the packet count with the tile body's length. With precinct sizes read from COD, PPx = PPy = 0 at resolution 0 (allowed by T.800 Table A.21) gives one precinct per sample: a 98-byte stream declaring 2048 × 2048 with no decomposition level peaks at 2 124 MB of working set and takes 2.2 s before it is refused as `InvalidData`, against 36 MB with default precincts (measured by check-it's proving agent, 2026-12-02).
- `jp2::jp2_codestream` computes `length - header_size` for each box; a declared length below the header size underflows.
- No fuzzing exists. `tests/phase9_j2k.rs` cuts the tile data of one fixture at every length and patches its header fields, and each gives an error.
