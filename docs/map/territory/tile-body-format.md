# tile-body-format

## What it is
The bytes between SOD and the end of a tile-part: the packets of the tile, each a packet header followed by the code-block bytes it announces (T.800 B.9, B.10), split into tile-parts at packet boundaries (B.11). This crate reads them; it writes none (see [public-api](public-api.md)).

## Governing decisions
**None.** `docs/agents/thegraph.md` records ITU-T T.800 as binding (maintainer, 2026-12-02). There is no tile-body writer: `encode` returns `UnsupportedFeature` until a conforming encoder exists (maintainer, 2026-12-02).

## Design model
Read from the source and run, 2026-12-02.
- `j2k::read_tile_parts` joins the bodies of a tile's tile-parts in `TPsot` order; since a tile-part ends at a packet boundary, the joined bytes are the tile's packet sequence (B.11).
- `tcd::decode_tile` builds, per component and resolution, the precinct partition and, per precinct and sub-band, the code-block grid (see [tile-pipeline](tile-pipeline.md)), then reads the packets in the order of the tile's progression order volumes from the start of the body: `pos += t2::read_packet(&body[pos..], layer, bands, syntax)` for each packet `pi::packet_order` gives ([packet-order](packet-order.md)).
- Each code-block collects its bytes, pass count and codeword segment lengths over all layers in a `t2::CodeBlock`; the block coder runs once, after every packet is read, on the concatenation. Where the code-block style terminates passes, a contribution carries one length per codeword segment (B.10.7.2, see [packet-coding](packet-coding.md)). SOP segments before packets and EPH markers after headers are skipped as COD allows.
- A body that ends before the last packet, a header running past the body, and a body length running past it are errors (`OutOfBounds` from the bit reader, `InvalidData` from `read_packet`); every cut of `gray_lossless.j2k`'s body errors (`tests/phase9_j2k.rs — truncated_tile_data_is_an_error_at_every_length`). Bytes left after the last packet are ignored. In a tile with a POC, a body that ends between two packets ends the tile's packets there, the rest being empty (B.12.3; see [codestream-framing](codestream-framing.md)); one that ends inside a packet is still an error.
- Before the packet order is built, a tile without POC whose header promises more packets than the body has bytes is refused, since every packet takes at least one byte. A POC tile may describe more packets than its body holds (B.12.3), so its packet list is bounded by the limit it is charged to, not by the body (`a_poc_may_describe_more_packets_than_the_tile_body_holds`).

## Code
- `src/tcd.rs — decode_tile`, `read_packets`
- `src/t2.rs — read_packet`, `CodeBlock`, `PrecinctBand`
- `src/j2k.rs — read_tile_part` (where the body starts and ends)
- Tests: `tests/reference_fixtures.rs`, `tests/phase7_t2.rs`, `tests/phase9_j2k.rs`

## Reference behaviour
- Every reversible fixture decodes to OpenJPEG 2.5.4's output sample for sample, among them several tile-parts per tile (`tile_parts.j2k`), SOP and EPH (`sop_eph.j2k`) and every code-block style (`cargo test --test reference_fixtures`, 2026-12-02). The irreversible ones decode to within 1 of it, which a misread packet would not give. Joining a tile's tile-parts in reverse order turns `several_tile_parts_per_tile` red.

## Cross-cutting invariants
**None.**

## Blast radius
- [packet-coding](packet-coding.md), [tag-tree](tag-tree.md), [bit-io](bit-io.md) — the body is read through them.
- [packet-order](packet-order.md) — the order packets are read in; another progression changes nothing here but the iterator.
- [tile-pipeline](tile-pipeline.md) — packets address code-blocks by precinct and band; the geometry there decides how many blocks each precinct band has, and a wrong count misreads every header after it.
- [block-coding](block-coding.md) — the header carries zero bit-planes, which become the block's bit-plane count against Mb from QCD.
- [codestream-framing](codestream-framing.md) — COD's SOP and EPH bits and each component's code-block style, from its COC or COD, set the body's syntax; PPM/PPT, which would move the headers out of it, are refused there.
- [reference-comparison](reference-comparison.md) — the fixture tests are what show a header misread.

## Known holes / open
- A codestream truncated inside a packet is refused, where OpenJPEG decodes what arrived; partial decoding of truncated streams is left out (maintainer, 2026-12-08, at #8), but for a POC tile cut between packets, which B.12.3 makes valid (see [codestream-framing](codestream-framing.md)).
- Files written by 0.1.0 and 0.1.1 in the private container no longer decode with this version.
