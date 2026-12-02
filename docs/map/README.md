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

`justjp2` is a pipeline of wrappers: the public API, the JP2 box container, the J2K marker segments, the tile grid, and inside each tile the level shift, colour transform, wavelet transform and block coder. Up to the start of a tile's data it follows the JPEG 2000 syntax. From there it does not: the tile body is a private container ([tile-body-format](territory/tile-body-format.md)), which is why standard files fail to decode and this crate's files fail elsewhere. Tracked: #1.

The largest gap is not one module. Seven modules were built and tested to the roadmap and are called by nothing on the `encode` / `decode` path: [quantization](territory/quantization.md), [packet-coding](territory/packet-coding.md), [packet-order](territory/packet-order.md), [tag-tree](territory/tag-tree.md), [bit-io](territory/bit-io.md), [batch-transforms](territory/batch-transforms.md), [htj2k-stub](territory/htj2k-stub.md). Four of them are the parts a standard tile body needs, and as written they are not yet the standard's form either.

The second gap is how the code is checked. Apart from header parsing of five fixtures and a check that the reference outputs of the reversible fixtures equal their sources, every test that runs is a round trip through this crate's own encoder and decoder, some with an error tolerance; the tests that compare decoded fixtures with OpenJPEG's output are ignored until standard decoding lands ([reference-comparison](territory/reference-comparison.md)). Deviations that both sides share are invisible to such tests; the notes on [block-coding](territory/block-coding.md) and [wavelet-transform](territory/wavelet-transform.md) each record one found by reading.

No decision record exists in the repo; every `## Governing decisions` is **None.**

## Territories

Outer surface
- [public-api](territory/public-api.md)
- [region-decoding](territory/region-decoding.md)
- [reduced-resolution-decoding](territory/reduced-resolution-decoding.md)
- [error-model](territory/error-model.md)

Wrapping
- [jp2-container](territory/jp2-container.md)
- [codestream-framing](territory/codestream-framing.md)
- [tiling](territory/tiling.md)
- [parallel-tile-encoding](territory/parallel-tile-encoding.md)
- [byte-io](territory/byte-io.md)

Inside a tile
- [tile-pipeline](territory/tile-pipeline.md)
- [tile-body-format](territory/tile-body-format.md)
- [rate-limiting](territory/rate-limiting.md)
- [block-coding](territory/block-coding.md)
- [mq-coder](territory/mq-coder.md)
- [wavelet-transform](territory/wavelet-transform.md)
- [colour-transform](territory/colour-transform.md)

Built, not on the encode / decode path
- [quantization](territory/quantization.md)
- [packet-coding](territory/packet-coding.md)
- [packet-order](territory/packet-order.md)
- [tag-tree](territory/tag-tree.md)
- [bit-io](territory/bit-io.md)
- [batch-transforms](territory/batch-transforms.md)
- [htj2k-stub](territory/htj2k-stub.md)

Quiet areas
- [reference-comparison](territory/reference-comparison.md)
- [ci](territory/ci.md)
- [crate-packaging](territory/crate-packaging.md)

## Cross-cutting invariants

- [subband-layout](invariant/subband-layout.md)
- [tile-bounds](invariant/tile-bounds.md)
