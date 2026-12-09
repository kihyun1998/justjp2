# tag-tree

## What it is
The tag tree: a quad-tree of minima used in standard packet headers to code, per code-block, the layer of first inclusion and the number of missing bit-planes (T.800 B.10.2).

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02).

## Design model
Read from the source and checked against T.800 (11/2015 edition) B.10.2, 2026-12-02. [packet-coding](packet-coding.md) holds two per precinct band.
- `TgtTree::create(w, h)` allocates levels by halving with a ceiling until 1×1, all nodes in one `Vec` with a per-level start index; a zero dimension is taken as one. `TgtTree::heap_bytes(w, h)` is what `create` allocates, both from the one level walk; `t2::PrecinctBand::new` charges it to the decode's limit (see [allocation-limit](allocation-limit.md)).
- Each node holds `value`, `low` (the lower bound known so far) and `known`.
- `decode(bio, h, v, threshold)` walks root to leaf, reading only the bits needed to tell whether the leaf is below `threshold`, and resumes from what earlier calls learned. It returns `Some(value)` when the leaf is below the threshold and `None` when it is known only to be at least that. `decode`, `encode` and `setvalue` find the node at each level from the leaf's coordinates shifted right by the level, and allocate nothing (see [allocation-limit](allocation-limit.md)).
- `setvalue` and `encode` write a tree; nothing calls them now. `reset` clears `low` and `known`.
- Input bound: the leaf grid size comes from the caller, who charges the tree first.

## Code
- `src/tgt.rs — TgtTree`, `TgtNode`
- Tests: `tests/phase1_tgt.rs`

## Reference behaviour
- The example of T.800 Figure B.12 and its NOTE (bits `01111`, `001`, `101` for the first three leaves) decodes to 1, 3, 2 (`tests/phase1_tgt.rs — decodes_the_t800_figure_b12_example`, 2026-12-02).

## Cross-cutting invariants
**None.**

## Blast radius
- [packet-coding](packet-coding.md) — its caller; the tree's state persists across the packets of a precinct.
- [bit-io](bit-io.md) — bit order and stuffing of what it reads.

## Known holes / open
- `encode` was checked only by round trips through `decode`, not against a reference bit sequence.
