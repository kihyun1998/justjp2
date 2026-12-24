# bit-io

## What it is
Bit-level reading and writing, most significant bit first, with the JPEG 2000 rule that a byte following `0xFF` carries only seven bits (T.800 B.10.1).

## Governing decisions
**None.**

## Design model
Read from the source and checked against T.800 (11/2015 edition) B.10.1, 2026-12-02. `BioReader` is on the decode path through [packet-coding](packet-coding.md) and [tag-tree](tag-tree.md); `BioWriter` has no caller in `src/`. The `features` target of [fuzzing](fuzzing.md) writes packet headers with it.
- `BioWriter` accumulates bits into a byte; after emitting `0xFF` the next byte takes seven bits (`byteout`). `flush` pads to a byte boundary; after a final `0xFF` the pending byte has seven bits free, so `flush` emits it, as B.10.1 requires.
- `BioReader` mirrors it: after reading `0xFF` it takes seven bits from the next byte. Reading past the end returns `OutOfBounds`.
- `inalign` drops the remaining bits of the current byte and, when the last byte read was `0xFF`, consumes the byte after it, which carries the stuffed bit and belongs to the header (B.10.1: a packet header never ends in `0xFF`). `numbytes` reports bytes consumed, which is how a packet header's length is found.
- The MQ coder does its own byte stuffing and does not use this module.

## Code
- `src/bio.rs — BioWriter`, `BioReader`
- Tests: `tests/phase1_bio.rs`

## Reference behaviour
**None.** No fixture has a packet header ending in `0xFF`; `tests/phase1_bio.rs — inalign_after_ff_consumes_the_stuffed_byte` covers the rule for the reader, and `flush_after_ff_writes_the_stuffed_byte_its_reader_takes` for the writer.

## Cross-cutting invariants
**None.**

## Blast radius
- [packet-coding](packet-coding.md) — it finds the end of a header with `numbytes` after `inalign`.
- [tag-tree](tag-tree.md) — everything it reads goes through here.
- [fuzzing](fuzzing.md) — `fuzz/src/packets.rs` assembles packets with `BioWriter`.

## Known holes / open
**None.**
