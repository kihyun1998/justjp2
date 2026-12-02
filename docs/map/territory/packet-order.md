# packet-order

## What it is
The packet iterator: the sequence of (layer, resolution, component, precinct) in which packets appear, for the five progression orders LRCP, RLCP, RPCL, PCRL and CPRL.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02); its Annex B defines the progressions.

## Design model
Read from the source only. `tcd::read_packets` builds a `PiIterator` in LRCP order for every tile it decodes (2026-12-02); [codestream-framing](codestream-framing.md) refuses the other four orders before it gets there.
- `PiIterator::new` builds the whole sequence into a `Vec<PacketIndex>` up front and then yields from it.
- Its input is counts only: components, resolutions per component, and a precinct count per component and resolution. It holds no coordinates, sub-sampling factors or precinct sizes.
- `generate_lrcp` nests layer, resolution, component, precinct index, skipping resolutions a component does not have. A resolution with no precincts yields no packets, as T.800 B.6 requires.
- Input bound: the sequence is as long as layers × precincts; `tcd::read_packets` refuses a header whose count exceeds the body's byte count before building it.
- `ProgOrder` and its `from_u8` live in `types.rs`; this is their only user.

## Code
- `src/pi.rs — PiIterator`, `PiImage`, `PiParams`, `PacketIndex`, `generate_lrcp`, `generate_rlcp`, `generate_rpcl`, `generate_pcrl`, `generate_cprl`
- `src/tcd.rs — read_packets` (the caller)
- `src/types.rs — ProgOrder`
- Tests: `tests/phase7_pi.rs`

## Reference behaviour
- LRCP: the order the OpenJPEG-made fixtures are read in; a misplaced packet misreads every header after it, and they decode exactly (`tests/reference_fixtures.rs`, 2026-12-02). The other four orders: **None.**

## Cross-cutting invariants
**None.**

## Blast radius
- [packet-coding](packet-coding.md) — the order here is the order packets must be written and read in.
- [codestream-framing](codestream-framing.md) — COD's progression byte and the POC marker choose the order; anything but LRCP is refused there.
- [tile-pipeline](tile-pipeline.md) — precinct counts come from its precinct partition.

## Known holes / open
- The three position-first orders (RPCL, PCRL, CPRL) are defined in T.800 by position on the reference grid, which depends on sub-sampling and precinct size. With counts as its only input, this iterator cannot follow that definition when components differ. Only `generate_lrcp` was read in full in this run; the other four generators need reading against T.800 B.12.
- Progression order changes (POC) are not modelled.
- `types.rs` also defines `J2K_MAXRLVLS`, `J2K_MAXBANDS` and `J2K_MAX_CBLK_SIZE`; nothing in `src/` enforces them.
