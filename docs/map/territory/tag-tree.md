# tag-tree

## What it is
The tag tree: a quad-tree of minima used in standard packet headers to code, per code-block, the layer of first inclusion and the number of missing bit-planes (T.800 B.10.2).

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02).

## Design model
Read from the source and checked against T.800 (11/2015 edition) B.10.2, 2026-12-02. [packet-coding](packet-coding.md) holds two per precinct band.
- `TgtTree::create(w, h)` allocates levels by halving with a ceiling until 1×1, all nodes in one `Vec` with a per-level start index; a zero dimension is taken as one. `TgtTree::heap_bytes(w, h)` is what `create` allocates, both from the one level walk; `t2::PrecinctBand::new` charges it to the decode's limit (see [allocation-limit](allocation-limit.md)).
- Each node holds `value`, `low` (the lower bound known so far) and `known`.
- `decode(bio, h, v, threshold)` walks root to leaf, reading only the bits needed to tell whether the leaf is below `threshold`, and resumes from what earlier calls learned. It returns `Some(value)` when the leaf is below the threshold and `None` when it is known only to be at least that, stopping at the first node that is not known. `decode_node` is the step at one node, given its parent's value as `least`, 0 at the root; [packet-coding](packet-coding.md) calls it itself, taking the first parent's value from `parent_value`, on the inclusion tree, so as to read only the nodes a packet has a bit for (#21). `decode`, `encode` and `setvalue` find the node at each level from the leaf's coordinates shifted right by the level, and allocate nothing (see [allocation-limit](allocation-limit.md)).
- `setvalue` and `encode` write a tree; nothing in `src/` calls them now, and the `features` target of [fuzzing](fuzzing.md) calls `encode`. `reset` clears `low` and `known`.
- Input bound: the leaf grid size comes from the caller, who charges the tree first.

## Code
- `src/tgt.rs — TgtTree`, `TgtTree::decode_node`, `TgtTree::parent_value`, `TgtNode`
- Tests: `tests/phase1_tgt.rs`

## Reference behaviour
- The example of T.800 Figure B.12 and its NOTE (bits `01111`, `001`, `101` for the first three leaves) decodes to 1, 3, 2 (`tests/phase1_tgt.rs — decodes_the_t800_figure_b12_example`, 2026-12-02).
- Below a node that is not known no bit of a leaf is read (`a_leaf_below_an_unknown_node_reads_no_bit_of_its_own`, worked by hand from B.10.2, 2026-12-22).

## Cross-cutting invariants
- [bounded-work](../invariant/bounded-work.md) — a walk from the root costs a step a level even where it reads no bit, so a caller that repeats it for each leaf in each packet does not hold it.

## Blast radius
- [packet-coding](packet-coding.md) — its caller; the tree's state persists across the packets of a precinct, and the reader keeps which nodes are known in step with it.
- [bit-io](bit-io.md) — bit order and stuffing of what it reads.
- [fuzzing](fuzzing.md) — `fuzz/src/features.rs` assembles packets with `TgtTree::encode`.

## Known holes / open
- `encode` was checked only by round trips through `decode`, not against a reference bit sequence.
