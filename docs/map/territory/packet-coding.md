# packet-coding

## What it is
Tier-2 packets: a packet header saying which code-blocks contribute, how many passes and how many bytes each, followed by those bytes (T.800 B.9, B.10). This crate decodes them; it has no packet writer.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02); its Annex B defines packets.

## Design model
Read from the source and checked against T.800 (11/2015 edition) A.8, B.10 and D.4 to D.6, 2026-12-02. Called by `tcd::read_packets` for every packet of the tile.
- `read_packet(data, layer, bands, syntax, budget)` reads one packet of `layer` for one precinct, `bands` being that precinct's sub-bands in packet order, and `syntax` whether the tile's COD allows SOP and EPH, and the code-block style of the precinct's component, from its COC or COD. When SOP is allowed and the packet starts with `0xFF91`, the six bytes of the SOP segment are skipped; `Lsop` other than 4 is `InvalidData`; `Nsop` is not checked, as OpenJPEG does not (`t2.c`, its "TODO : check the Nsop value"). SOP is optional per packet (A.8.1). The first header bit says whether the packet is empty (B.10.3).
- Per band, per code-block in raster order (B.10.8): inclusion is one bit for a block included before, else the band's inclusion tag tree against threshold `layer + 1` (B.10.4); on first inclusion the zero bit-plane count P comes from the band's second tag tree, queried with thresholds 1, 2, … until the leaf is known (B.10.5; at most 292, Mb's largest value of 37 (B.10.6, NOTE) plus the largest ROI shift of 255 (A.6.3), since with a region of interest a block counts Mb + s bit-planes (H-3); the band's own Mb + s is checked in `tcd`); the pass count follows Table B.4 (`read_num_passes`); `Lblock` grows by the run of 1 bits before a 0, once per contribution.
- Lengths (B.10.7): the new passes are cut after each pass the code-block style terminates (`CblkStyle::terminates_after`, Tables D.8 and D.9) and after the last one, and one length is read per piece, of `Lblock + floor(log2 passes in the piece)` bits (B.10.7.1, B.10.7.2). Without TERMALL or BYPASS that is one length per contribution. A piece that starts where the previous packet left a segment open adds to that segment; every other piece starts a new one. Each length goes into its code-block as it is read, and the block keeps the sum of what this packet gives it until the body is read; the storage of the lengths is charged to the decode's `Budget` as it grows (`budget::grow`, #15; how is in [allocation-limit](allocation-limit.md)), and so, since #17, is that of each block's coded bytes, which `read_bodies` copies from the body. `CodeBlock.segments` holds the length of each codeword segment, which the block decoder takes (see [block-coding](block-coding.md)). The rule for where segments end is the one `t1` decodes by, so both sides share it.
- `read_packet` reads a packet from the tile data: an SOP segment, the header, an EPH marker, the bodies. `read_packed_packet` reads one whose header PPM or PPT carry: the header and its EPH from the headers, the SOP segment and the bodies from the body, returning both lengths. Both share `read_header` and `read_bodies`.
- The header ends with `BioReader::inalign`, which consumes the byte stuffed after a final 0xFF (B.10.1). With EPH required, `0xFF92` must follow, else `InvalidData`; it is skipped. The bodies follow in header order, which is the bands' order and each band's raster order of code-blocks, and are appended to each `CodeBlock.data`.
- State that lives across layers (inclusion, P, `Lblock`, passes, bytes, segments, the two tag trees) is held in `PrecinctBand` and `CodeBlock`, owned by the caller. `PrecinctBand::new` charges its code-block records and its two tag trees to the decode's `Budget` before allocating them (see [allocation-limit](allocation-limit.md)); the segment lengths and the bytes a packet adds are charged as above.
- Input bound: a length field wider than 32 bits, a body past the data, a missing EPH, an SOP segment of the wrong length and a P beyond 37 are `InvalidData`; a header past the data is `OutOfBounds` from the bit reader. `Lblock` and the pass total saturate rather than overflow.

## Code
- `src/t2.rs — read_packet`, `read_packed_packet`, `read_header`, `read_bodies`, `skip_sop`, `read_num_passes`, `read_zero_bitplanes`, `CodeBlock`, `PrecinctBand`, `PacketSyntax`
- `src/t1.rs — CblkStyle::terminates_after` (where segments end)
- Tests: `tests/phase7_t2.rs`

## Reference behaviour
- Table B.4 at every boundary (1, 2, 3, 4, 5, 6, 36, 37, 164 passes) and the four-layer `Lblock` example of B.10.7.1, NOTE 1, decode as T.800 gives them (`tests/phase7_t2.rs`, 2026-12-02).
- The bypass example of B.10.7.2, NOTE (passes 9 to 13, lengths 6, 75, 134 and 192 after `Lblock` grows to 8) reads as T.800 gives it, the first piece joining the open segment (`bypass_lengths_follow_the_example_of_b_10_7_2`); an SOP before and an EPH after a header are skipped, and a missing EPH is named (`tests/phase7_t2.rs`, 2026-12-02).
- OpenJPEG-made packets decode to OpenJPEG's samples (`tests/reference_fixtures.rs`, 2026-12-02): single-layer and three-layer, with one and several code-blocks per precinct band, with SOP and EPH (`sop_eph.j2k`), and with each code-block style (`style_*.j2k`, three layers, so segments cross packets), and with bypass and termination on each pass in 8×8 code-blocks, 630 segments in one packet header (`termall.j2k`, 2026-12-09). Treating every piece as a new segment, or reading one length per contribution under TERMALL or BYPASS, turns them red.

## Cross-cutting invariants
- [coder-contexts-across-segments](../invariant/coder-contexts-across-segments.md) — where a codeword segment ends, read here and decoded in [block-coding](block-coding.md).
- [bounded-work](../invariant/bounded-work.md) — not held yet: every packet visits every code-block of its precinct (Tracked: #21).

## Blast radius
- [tile-body-format](tile-body-format.md) — this is how the body is read.
- [tag-tree](tag-tree.md) — inclusion and zero bit-planes go through it; its state must persist across the packets of a precinct.
- [packet-order](packet-order.md) — a packet has no meaning without knowing which layer, resolution, component and precinct it belongs to.
- [block-coding](block-coding.md) — the passes counted here are the passes the block coder decodes; P becomes its bit-plane count.
- [bit-io](bit-io.md) — header bit order and stuffing.
- [codestream-framing](codestream-framing.md) — COD's SOP and EPH bits and each component's code-block style, from its COC or COD, set this syntax.

## Known holes / open
- No packet writer exists.
