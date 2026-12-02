# tile-body-format

## What it is
The bytes between SOD and the next marker: how the coded code-blocks of a tile are laid out. In this crate it is a private container, not the packet structure of JPEG 2000. This is the reason the crate cannot read standard files and standard decoders cannot read its output.

## Governing decisions
**None.** `docs/agents/thegraph.md` records ITU-T T.800 as binding (maintainer, 2026-12-02), which makes this format a defect, not a design choice. No record says it was meant as a stage; the source calls it "simplified T2 format" and `tests/phase11_compat.rs` says standard packet parsing "is not yet implemented".

## Design model
Read from the source only.
- Layout: a `u32` count of code-blocks; then one 24-byte header per block — component (`u16`), subband index (`u16`), x and y offset inside the subband (`u16` each), width and height (`u16` each), bit-plane count (`u32`), pass count (`u32`), data length (`u32`); then every block's coded bytes concatenated in header order. All fields are little-endian.
- Blocks appear in the order the encoder visits them: component, then subband (LL first, then HL, LH, HH from coarsest to finest), then rows of blocks.
- The decoder trusts the headers: positions, sizes and lengths are used as read (see [error-model](error-model.md)). A block with zero passes or zero bit-planes is skipped.
- There are no layers, no precincts, no resolutions-in-order, no packet headers, no tag trees, and no marker emulation prevention: the body can contain byte pairs that look like markers.
- Because the block count is the first field, a standard file's first packet bytes are read as a count, and the check `data.len() < 4 + count * 24` fails. That is the `"encoded tile header truncated"` error in #1.

## Code
- `src/tcd.rs — EncodedCblk`, the "Assemble" section of `encode_tile`, the header parse at the top of `decode_tile`

## Reference behaviour
- Every OpenJPEG-made file tried fails at this parse, and this crate's output decodes elsewhere as flat grey: kihyun1998/justpdf#230 (2026-10-06). Tracked: #1.

## Cross-cutting invariants
**None.** The layout is written and read in one file by two functions; the rule lives here.

## Blast radius
- [packet-coding](packet-coding.md), [packet-order](packet-order.md), [tag-tree](tag-tree.md), [bit-io](bit-io.md) — replacing this body with standard packets means these four, none of which the pipeline calls today, become the body; each was built without a caller and is not yet the standard form (see their notes).
- [tile-pipeline](tile-pipeline.md) — standard packets address blocks by precinct and resolution, not by sample offset; the way blocks are cut has to change with the body.
- [block-coding](block-coding.md) — the body carries the bit-plane count directly; packets carry zero bit-planes relative to a maximum that comes from quantization parameters.
- [quantization](quantization.md) — that maximum, and the guard bits, come from QCD.
- [codestream-framing](codestream-framing.md) — the fields of COD that are ignored today (progression, precincts, SOP/EPH, code-block style) are exactly the ones packets need.
- [rate-limiting](rate-limiting.md) — truncation cuts this container at a byte count.
- [reference-comparison](reference-comparison.md) — the ignored decoding tests in `tests/reference_fixtures.rs` go green as standard tile bodies are read.
- [crate-packaging](crate-packaging.md) — the README and changelog describe the published crate as a full Part 1 codec.

## Known holes / open
- Standard tile bodies are not read or written. Tracked: #1.
- Field widths cap a tile silently: offsets and sizes are cast to `u16`, so a subband wider or taller than 65535 samples wraps.
- Files written by 0.1.0 and 0.1.1 in this format exist wherever the crate was used to encode; whether a conforming version should still read them is undecided.
