# bit-io

## What it is
Bit-level reading and writing, most significant bit first, with the JPEG 2000 rule that a byte following `0xFF` carries only seven bits.

## Governing decisions
**None.**

## Design model
Read from the source only. Its users are [tag-tree](tag-tree.md) and [packet-coding](packet-coding.md), neither of which the codec calls, so this module is not on the `encode` / `decode` path either.
- `BioWriter` accumulates bits into a byte; after emitting `0xFF` the next byte takes seven bits (`byteout`). `flush` pads to a byte boundary.
- `BioReader` mirrors it: after reading `0xFF` it takes seven bits from the next byte. Reading past the end returns `OutOfBounds`.
- `inalign` drops the remaining bits of the current byte and clears the after-`0xFF` state; `numbytes` reports bytes consumed, which is how a packet header's length is found.
- The MQ coder does its own byte stuffing and does not use this module.

## Code
- `src/bio.rs — BioWriter`, `BioReader`
- Tests: `tests/phase1_bio.rs`

## Reference behaviour
**None.**

## Cross-cutting invariants
**None.**

## Blast radius
- [packet-coding](packet-coding.md) — it finds the end of a header with `numbytes` after `inalign`; a header ending in `0xFF` is where a stuffing rule mistake shows.
- [tag-tree](tag-tree.md) — everything it codes goes through here.

## Known holes / open
- Whether `flush` and `inalign` handle a final `0xFF` byte the way T.800 B.10.1 requires (an extra stuffed byte) was not checked.
