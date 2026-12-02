# byte-io

## What it is
Big-endian byte reading and writing: free functions over a slice at an offset, a cursor-based `SliceReader`, and a growing `VecWriter`.

## Governing decisions
**None.**

## Design model
Read from the source only.
- Every read is bounds-checked and returns an error instead of panicking; this is the layer that makes truncated marker segments and boxes fail cleanly.
- `SliceReader::read_bytes` returns a borrowed sub-slice of the input, so the JP2 layer hands the codestream on without copying.
- `seek` to exactly the end is allowed (`tests/phase0_stream.rs — slice_reader_seek_to_end_is_ok`).
- `VecWriter` writes cannot fail.
- All multi-byte values are big-endian. The tile body does not go through this module and is little-endian (see [tile-body-format](tile-body-format.md)).

## Code
- `src/stream.rs — read_u8`, `read_u16_be`, `read_u32_be`, `read_u64_be`, `write_u8`, `write_u16_be`, `write_u32_be`, `SliceReader`, `VecWriter`
- Tests: `tests/phase0_stream.rs`

## Reference behaviour
**None.**

## Cross-cutting invariants
**None.**

## Blast radius
- [codestream-framing](codestream-framing.md), [jp2-container](jp2-container.md), [htj2k-stub](htj2k-stub.md) — they rely on a short read being an `Err`, and do no length checks of their own before reading.
- [error-model](error-model.md) — the error variant returned here is what a truncated file surfaces as.

## Known holes / open
**None.**
