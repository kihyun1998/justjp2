# tile-body-format

## What it is
The bytes between SOD and the end of a tile-part: the packets of the tile, each a packet header followed by the code-block bytes it announces (T.800 B.9, B.10). This crate reads them; it writes none (see [public-api](public-api.md)).

## Governing decisions
**None.** `docs/agents/thegraph.md` records ITU-T T.800 as binding (maintainer, 2026-12-02). There is no tile-body writer: `encode` returns `UnsupportedFeature` until a conforming encoder exists (maintainer, 2026-12-02).

## Design model
Read from the source and run, 2026-12-02.
- `tcd::decode_tile` builds, per component and resolution, the precinct partition and, per precinct and sub-band, the code-block grid (see [tile-pipeline](tile-pipeline.md)), then reads the packets in LRCP order from the start of the body: `pos += t2::read_packet(&body[pos..], layer, bands)` for each packet the [packet-order](packet-order.md) iterator yields.
- Each code-block collects its bytes and pass count over all layers in a `t2::CodeBlock`; the block coder runs once, after every packet is read, on the concatenation.
- Only one codeword segment per contribution is read: the code-block styles that terminate passes (TERMALL, BYPASS) are refused in [codestream-framing](codestream-framing.md), so the length field is always the single-segment form of B.10.7.1.
- A body that ends before the last packet, a header running past the body, and a body length running past it are errors (`OutOfBounds` from the bit reader, `InvalidData` from `read_packet`); every cut of `gray_lossless.j2k`'s body errors (`tests/phase9_j2k.rs — truncated_tile_data_is_an_error_at_every_length`). Bytes left after the last packet are ignored.
- Before the packet order is built, a header promising more packets than the body has bytes is refused, since every packet takes at least one byte.

## Code
- `src/tcd.rs — decode_tile`, `read_packets`
- `src/t2.rs — read_packet`, `CodeBlock`, `PrecinctBand`
- `src/j2k.rs — read_tile_part` (where the body starts and ends)
- Tests: `tests/reference_fixtures.rs`, `tests/phase7_t2.rs`, `tests/phase9_j2k.rs`

## Reference behaviour
- Every reversible single-tile fixture decodes to OpenJPEG 2.5.4's output sample for sample: `gray_lossless`, `rgb_lossless`, `multi_res`, `gray_layers` (16×16 code-blocks, 3 layers), `rgb_layers` (8×4 code-blocks, 3 layers) and `gray_lossless.jp2` (`cargo test --test reference_fixtures`, 2026-12-02). The irreversible ones, `gray_lossy` and `rgb_lossy`, decode to within 1 of it, which a misread packet would not give (#4, 2026-12-02).

## Cross-cutting invariants
**None.**

## Blast radius
- [packet-coding](packet-coding.md), [tag-tree](tag-tree.md), [bit-io](bit-io.md) — the body is read through them.
- [packet-order](packet-order.md) — the order packets are read in; another progression changes nothing here but the iterator.
- [tile-pipeline](tile-pipeline.md) — packets address code-blocks by precinct and band; the geometry there decides how many blocks each precinct band has, and a wrong count misreads every header after it.
- [block-coding](block-coding.md) — the header carries zero bit-planes, which become the block's bit-plane count against Mb from QCD.
- [codestream-framing](codestream-framing.md) — SOP, EPH, PPM/PPT and code-block styles change the body's syntax and are refused there.
- [reference-comparison](reference-comparison.md) — the fixture tests are what show a header misread.

## Known holes / open
- Several tiles, several tile-parts, other progressions, precinct sizes, SOP/EPH and termination styles are refused, not read. Tracked: #5.
- A codestream truncated inside a packet is refused, where OpenJPEG decodes what arrived; whether to decode partial streams is not decided.
- Files written by 0.1.0 and 0.1.1 in the private container no longer decode with this version.
