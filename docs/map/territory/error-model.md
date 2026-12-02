# error-model

## What it is
How failure is reported: the `Jp2Error` enum and the `Result` alias, and the line between an error returned and a panic.

## Governing decisions
**None.**

## Design model
Read from the source only.
- `Jp2Error` has seven variants: `Io`, `InvalidMarker`, `InvalidData`, `UnsupportedFeature`, `BufferTooSmall`, `OutOfBounds`, `InvalidState`. It implements `Display`, `Error` and `From<std::io::Error>`, and is `Send + Sync` (`tests/phase0_error.rs`).
- Byte-level reads are checked: `SliceReader` returns an error past the end (see [byte-io](byte-io.md)).
- Above that level, sizes taken from the input are used unchecked, so a malformed file can panic instead of returning an error. The sites are under *Known holes / open*.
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
Unbounded or unchecked outside input, read from the source and not run:
- `j2k::j2k_decode_with_reduce` allocates `out_w * out_h` per component from SIZ with no cap, and the `u32` product can overflow.
- `j2k — ceil_div` divides by `tile_width` / `tile_height` from SIZ; zero panics. `width - tile_x_offset` underflows when the offset exceeds the size.
- `tcd::decode_tile` slices `data[data_offset..data_offset + data_len]` and indexes the component and subband lists with values read from the tile body.
- `tcd — encode_tile` / `decode_tile` compute `1 << (precision - 1)`; Ssiz allows a precision the shift cannot hold, and 0 underflows.
- `jp2::jp2_decode` computes `length - header_size` for each box; a declared length below the header size underflows.
- No fuzzing or malformed-input test exists.
