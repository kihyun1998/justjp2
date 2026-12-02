# packet-order

## What it is
The packet iterator: the sequence of (layer, resolution, component, precinct) in which packets appear, for the five progression orders LRCP, RLCP, RPCL, PCRL and CPRL.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02); its Annex B defines the progressions.

## Design model
Read from the source only. **Nothing in `encode` or `decode` calls this module** (no `use crate::pi` in `src/`, 2026-12-02); only `tests/phase7_pi.rs` does.
- `PiIterator::new` builds the whole sequence into a `Vec<PacketIndex>` up front and then yields from it.
- Its input is counts only: components, resolutions per component, and a precinct count per component and resolution. It holds no coordinates, sub-sampling factors or precinct sizes.
- `generate_lrcp` nests layer, resolution, component, precinct index, skipping resolutions a component does not have.
- `ProgOrder` and its `from_u8` live in `types.rs`; this is their only user.

## Code
- `src/pi.rs — PiIterator`, `PiImage`, `PiParams`, `PacketIndex`, `generate_lrcp`, `generate_rlcp`, `generate_rpcl`, `generate_pcrl`, `generate_cprl`
- `src/types.rs — ProgOrder`
- Tests: `tests/phase7_pi.rs`

## Reference behaviour
**None.**

## Cross-cutting invariants
**None.**

## Blast radius
- [packet-coding](packet-coding.md) — the order here is the order packets must be written and read in.
- [codestream-framing](codestream-framing.md) — COD's progression byte and the POC marker choose the order; both are dropped today, and the writer hard-codes LRCP.
- [tile-pipeline](tile-pipeline.md) — precinct counts would have to come from a precinct partition that does not exist yet.

## Known holes / open
- The three position-first orders (RPCL, PCRL, CPRL) are defined in T.800 by position on the reference grid, which depends on sub-sampling and precinct size. With counts as its only input, this iterator cannot follow that definition when components differ. Only `generate_lrcp` was read in full in this run; the other four generators need reading against T.800 B.12.
- Progression order changes (POC) are not modelled.
- `types.rs` also defines `J2K_MAXRLVLS`, `J2K_MAXBANDS` and `J2K_MAX_CBLK_SIZE`; nothing in `src/` enforces them.
