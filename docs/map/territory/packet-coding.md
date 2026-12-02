# packet-coding

## What it is
Tier-2 packets: a packet header saying which code-blocks contribute, how many passes and how many bytes each, followed by those bytes, with optional SOP and EPH markers.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02); its Annex B defines packets.

## Design model
Read from the source only. **Nothing in `encode` or `decode` calls this module** (no `use crate::t2` in `src/`, 2026-12-02); only `tests/phase7_t2.rs` does. The module doc calls its header coding "simplified".
- Header: one bit for empty or not; per code-block one inclusion bit; then, if included, the zero-bit-plane count as a raw 8-bit value, the pass count as a variable-length code, a 2-bit count of length bytes, and the length in that many bytes.
- It uses no tag tree (no reference to `tgt` in the file) and no `Lblock` state, and takes no layer, so a block is described in full every time it appears. `decode_packet` receives `_first_inclusion` and ignores it.
- The pass-count code spends 4 bits `1100` then 2 bits for 3..5 passes and `1101` then 5 bits for 6..36; the source cites T.800 Table B.4 for it.
- SOP is written with a sequence number of 0 every time; the reader skips 6 bytes if it sees one.
- Bits go through [bit-io](bit-io.md), so a `0xFF` in the header is followed by a stuffed bit.
- Input bound: `decode_packet` checks each body length against the remaining bytes and returns `OutOfBounds`; the caller supplies the code-block count.

## Code
- `src/t2.rs — encode_packet`, `decode_packet`, `CblkContribution`, `PacketData`, `encode_num_passes`, `decode_num_passes`, `length_num_bytes`
- Tests: `tests/phase7_t2.rs`

## Reference behaviour
**None.** No packet from a reference stream was ever parsed: every OpenJPEG fixture fails to decode past its main header, and the tests that compare its samples are ignored until #3 to #5 (see [reference-comparison](reference-comparison.md)).

## Cross-cutting invariants
**None.**

## Blast radius
- [tile-body-format](tile-body-format.md) — this is what would replace it; the two describe the same thing in incompatible ways.
- [tag-tree](tag-tree.md) — standard headers code inclusion and zero bit-planes through two tag trees per precinct band; this file has to start using them.
- [packet-order](packet-order.md) — a packet has no meaning without knowing which layer, resolution, component and precinct it belongs to.
- [block-coding](block-coding.md) — packets split a block's passes across layers and need true per-pass lengths.
- [bit-io](bit-io.md) — header bit order and stuffing.
- [codestream-framing](codestream-framing.md) — SOP and EPH use are signalled in COD's coding style, which is read and dropped today.

## Known holes / open
- As written this is not the T.800 packet header: raw 8-bit zero bit-planes, a byte-count length field, and no tag trees. A standard stream cannot be parsed with it. Tracked: #1.
- The pass-count code differs from the table as it is usually given (3, 4, 5 as `1100`, `1101`, `1110`; 6..36 after `1111`). Needs confirming against T.800 Table B.4.
- The 37-or-more branch of `decode_num_passes` reads four more prefix bits without checking them.
