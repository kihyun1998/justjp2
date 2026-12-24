# Territory map

<!-- grill-map build stamp: 5847812 -->
<!-- grill-map synced at: c407601 (2026-03-20) -->

The territory map of `justjp2`. It answers two questions before a change is designed:

- **If I touch this, what else moves?** Open the territory's note and read `## Blast radius`, then each note under `## Cross-cutting invariants`.
- **What decision is this shape derived from?** Read `## Governing decisions` and `## Design model`.

A measured value, an outside constraint and the reason behind a design judgement go to a note here. Notes are added as they come up, or all at once with `grill-map`, which also reads hand-written notes as leads and keeps their paths.

## How to read it

- `## Blast radius` is a checklist. Each edge gives the assumption two areas share; an edge with nothing to do for your change is a correct outcome.
- `## Governing decisions` answers why. **None.** is itself the answer: nothing was decided on record, and the shape comes from the source alone.
- An empty section keeps its heading and the sentinel `**None.**`.
- Section headings are the same strings in every note.
- Code is named by symbol, `file — Type::method`, never by line number.
- A fact another artifact owns is linked, not restated. An issue is cited as `Tracked: #n`, as evidence, not as a status.
- Every claim carries where it came from: a symbol, a command and its date, an issue and its date, or `(maintainer, date)`. "Read from the source, not run" means exactly that.

## What the map cannot answer

Source files, tests and issues are text inside notes, not nodes: there is no note per file. The map records what was true at the synced-at commit above; it does not know about later commits until it is updated.

## Scope and what an absent note means

A territory is an area of what the system does, not a folder. A note exists when something in the repo commits to the area: code, a test, an open issue with a design. An idea with nothing behind it has no note, and that absence is correct.

Out of scope, with no note:
- `roadmap.md` — the build plan, written before the code, deleted after `c407601`. Notes that cite "the roadmap" or a step number mean that version (`git show c407601:roadmap.md`); they record where the plan and the code differ.
- `docs/agents/` — setup for agent skills; `docs/agents/thegraph.md` is cited where it records the reference sources.
- `target/` — build output.

## What the reading found that belongs to no single note

`justjp2` is a decoder built as a pipeline of wrappers: the public API, the JP2 box container, the J2K marker segments, and inside the tile its packets, the block coder, the wavelet transform, the colour transform and the level shift. Since #3 it reads the tile body as T.800 packets ([tile-body-format](territory/tile-body-format.md)) and decodes reversible codestreams exactly, since #4 irreversible ones as T.800 defines them, within 1 of OpenJPEG's output on the 8-bit reference fixtures, since #5 any tiling, tile-parts, progression order, precincts, SOP/EPH and code-block style, and at a reduced resolution, and since #6 sub-sampled components, image and tile offsets and QCC, with every size read from the input checked ([error-model](territory/error-model.md)), and since #7 under a caller's limit on the bytes one decode allocates ([allocation-limit](territory/allocation-limit.md)), and since #11 COC's per-component coding and RGN's Maxshift region of interest, and since #14 a JP2 file's palette, component mapping and channel definition, returning its colour specification ([jp2-container](territory/jp2-container.md)); what it does not read yet it refuses with `UnsupportedFeature` in [codestream-framing](territory/codestream-framing.md). The encoder of 0.1.x wrote a private tile body and was withdrawn: `encode` returns `UnsupportedFeature` (maintainer, 2026-12-02). Tracked: #1.

Two modules were built to the roadmap and are called by nothing in `src/`: [batch-transforms](territory/batch-transforms.md), [htj2k-stub](territory/htj2k-stub.md). The encoder-side halves of the block coder, the wavelet and colour transforms, the quantization, the MQ coder, the tag tree and the bit writer stay in the tree with no caller in `src/`; [fuzzing](territory/fuzzing.md) calls the last two.

Decoding is checked against OpenJPEG-made fixtures sample for sample, and the module tests against T.800's own examples and tables ([reference-comparison](territory/reference-comparison.md)).

No decision record exists in the repo. The decisions that shape a territory are recorded on its issues and in the note's `## Governing decisions`; most notes' is **None.**, and [allocation-limit](territory/allocation-limit.md), [ci](territory/ci.md), [codestream-framing](territory/codestream-framing.md), [crate-packaging](territory/crate-packaging.md), [error-model](territory/error-model.md), [fuzzing](territory/fuzzing.md), [jp2-container](territory/jp2-container.md), [public-api](territory/public-api.md), [quantization](territory/quantization.md) and [region-decoding](territory/region-decoding.md) hold some.

## Territories

Outer surface
- [public-api](territory/public-api.md)
- [region-decoding](territory/region-decoding.md)
- [reduced-resolution-decoding](territory/reduced-resolution-decoding.md)
- [error-model](territory/error-model.md)
- [allocation-limit](territory/allocation-limit.md)

Wrapping
- [jp2-container](territory/jp2-container.md)
- [codestream-framing](territory/codestream-framing.md)
- [tiling](territory/tiling.md)
- [byte-io](territory/byte-io.md)

Inside a tile
- [tile-pipeline](territory/tile-pipeline.md)
- [tile-body-format](territory/tile-body-format.md)
- [packet-coding](territory/packet-coding.md)
- [packet-order](territory/packet-order.md)
- [tag-tree](territory/tag-tree.md)
- [bit-io](territory/bit-io.md)
- [block-coding](territory/block-coding.md)
- [mq-coder](territory/mq-coder.md)
- [quantization](territory/quantization.md)
- [wavelet-transform](territory/wavelet-transform.md)
- [colour-transform](territory/colour-transform.md)

Built, not on the decode path
- [batch-transforms](territory/batch-transforms.md)
- [htj2k-stub](territory/htj2k-stub.md)

Quiet areas
- [reference-comparison](territory/reference-comparison.md)
- [fuzzing](territory/fuzzing.md)
- [ci](territory/ci.md)
- [crate-packaging](territory/crate-packaging.md)

## Cross-cutting invariants

- [bounded-work](invariant/bounded-work.md)
- [coder-contexts-across-segments](invariant/coder-contexts-across-segments.md)
- [input-bounded-sizes](invariant/input-bounded-sizes.md)
- [subband-layout](invariant/subband-layout.md)
- [tile-bounds](invariant/tile-bounds.md)
