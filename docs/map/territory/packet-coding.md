# packet-coding

## What it is
Tier-2 packets: a packet header saying which code-blocks contribute, how many passes and how many bytes each, followed by those bytes (T.800 B.9, B.10). This crate decodes them; it has no packet writer.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02); its Annex B defines packets.

## Design model
Read from the source and checked against T.800 (11/2015 edition) B.10, 2026-12-02. Called by `tcd::read_packets` for every packet of the tile.
- `read_packet(data, layer, bands)` reads one packet of `layer` for one precinct, `bands` being that precinct's sub-bands in packet order. The first bit says whether the packet is empty (B.10.3).
- Per band, per code-block in raster order (B.10.8): inclusion is one bit for a block included before, else the band's inclusion tag tree against threshold `layer + 1` (B.10.4); on first inclusion the zero bit-plane count P comes from the band's second tag tree, queried with thresholds 1, 2, … until the leaf is known (B.10.5, at most 37); the pass count follows Table B.4 (`read_num_passes`); `Lblock` grows by the run of 1 bits before a 0 and the length takes `Lblock + floor(log2 passes)` bits (B.10.7.1).
- The header ends with `BioReader::inalign`, which consumes the byte stuffed after a final 0xFF (B.10.1). The bodies follow in header order and are appended to each `CodeBlock.data`.
- State that lives across layers (inclusion, P, `Lblock`, passes, bytes, the two tag trees) is held in `PrecinctBand` and `CodeBlock`, owned by the caller.
- Input bound: a length field wider than 32 bits, a body past the data and a P beyond 37 are `InvalidData`; a header past the data is `OutOfBounds` from the bit reader. `Lblock` and the pass total saturate rather than overflow.

## Code
- `src/t2.rs — read_packet`, `read_num_passes`, `read_zero_bitplanes`, `CodeBlock`, `PrecinctBand`
- Tests: `tests/phase7_t2.rs`

## Reference behaviour
- Table B.4 at every boundary (1, 2, 3, 4, 5, 6, 36, 37, 164 passes) and the four-layer `Lblock` example of B.10.7.1, NOTE 1, decode as T.800 gives them (`tests/phase7_t2.rs`, 2026-12-02).
- OpenJPEG-made packets, single-layer and three-layer, with one and several code-blocks per precinct band, decode to OpenJPEG's samples (`tests/reference_fixtures.rs`).

## Cross-cutting invariants
**None.**

## Blast radius
- [tile-body-format](tile-body-format.md) — this is how the body is read.
- [tag-tree](tag-tree.md) — inclusion and zero bit-planes go through it; its state must persist across the packets of a precinct.
- [packet-order](packet-order.md) — a packet has no meaning without knowing which layer, resolution, component and precinct it belongs to.
- [block-coding](block-coding.md) — the passes counted here are the passes the block coder decodes; P becomes its bit-plane count.
- [bit-io](bit-io.md) — header bit order and stuffing.
- [codestream-framing](codestream-framing.md) — SOP, EPH and termination styles change this syntax and are refused there.

## Known holes / open
- SOP and EPH markers are not read, and a contribution with several codeword segments (TERMALL, BYPASS) is not. Tracked: #5.
- No packet writer exists.
