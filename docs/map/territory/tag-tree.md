# tag-tree

## What it is
The tag tree: a quad-tree of minima used in standard packet headers to code, per code-block, the layer of first inclusion and the number of missing bit-planes.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02).

## Design model
Read from the source only. **Nothing in `encode` or `decode` calls this module**, and neither does `t2` (no `use crate::tgt` in `src/`, 2026-12-02); only `tests/phase1_tgt.rs` does.
- `TgtTree::create(w, h)` allocates levels by halving with a ceiling until 1×1, all nodes in one `Vec` with a per-level start index.
- Each node holds `value`, `low` (the lower bound known so far) and `known`.
- `setvalue` writes a leaf and propagates the minimum upward; `encode` and `decode` take a leaf and a threshold and write or read bits through [bit-io](bit-io.md); `reset` clears the state.
- Input bound: the leaf grid size comes from the caller.

## Code
- `src/tgt.rs — TgtTree`, `TgtNode`
- Tests: `tests/phase1_tgt.rs`

## Reference behaviour
**None.** Tested by its own round trips only.

## Cross-cutting invariants
**None.**

## Blast radius
- [packet-coding](packet-coding.md) — its intended and absent caller; the tree's state has to persist across the packets of a precinct, which the current stateless packet functions cannot hold.
- [bit-io](bit-io.md) — bit order and stuffing of what it emits.

## Known holes / open
- Unused by the codec. Tracked: #1.
- `encode` and `decode` were not read line by line in this run; that they emit the standard's bit sequence is unverified.
