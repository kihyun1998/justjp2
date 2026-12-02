# error-model

## What it is
How failure is reported: the `Jp2Error` enum and the `Result` alias, and the line between an error returned and a panic.

## Governing decisions
**None.**

## Design model
Read from the source only.
- `Jp2Error` has seven variants: `Io`, `InvalidMarker`, `InvalidData`, `UnsupportedFeature`, `BufferTooSmall`, `OutOfBounds`, `InvalidState`. It implements `Display`, `Error` and `From<std::io::Error>`, and is `Send + Sync` (`tests/phase0_error.rs`).
- Byte-level reads are checked: `SliceReader` returns an error past the end (see [byte-io](byte-io.md)).
- The decoder answers a codestream it does not read yet with `UnsupportedFeature` and one that breaks T.800 with `InvalidData`; [codestream-framing](codestream-framing.md) draws that line. A QCD quantization style that T.800 Tables A.29 and A.30 do not pair with the wavelet transform is `InvalidData`, the 5/3 with style 1 or 2 included (maintainer, 2026-12-02). `OutOfBounds` comes from data that ends early (the bit reader, `SliceReader`).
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
- `tcd::decode_code_blocks` allocates `width * height` `i32` per component from SIZ, and on the irreversible path `tcd::dequantize` allocates the same count of `f64` again; the product is checked for overflow but not capped, so a large declared image exhausts memory before any packet is read. `t2::PrecinctBand::new` allocates one `CodeBlock` per code-block of a precinct band, up to `2^15 / 4` across and down.
- `jp2::jp2_decode` computes `length - header_size` for each box; a declared length below the header size underflows.
- No fuzzing exists. `tests/phase9_j2k.rs` cuts the tile data of one fixture at every length and patches its header fields, and each gives an error.
