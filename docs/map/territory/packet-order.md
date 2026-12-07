# packet-order

## What it is
The sequence of (layer, resolution, component, precinct) in which a tile's packets appear, for the five progression orders LRCP, RLCP, RPCL, PCRL and CPRL.

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02); B.12.1 defines the progressions.

## Design model
Read from the source and checked against T.800 (11/2015 edition) B.12.1 and Equation B-20, rendered from the PDF, 2026-12-02. `tcd::read_packets` calls `pi::packet_order` once per tile with the order from the tile's COD; each `tcd` resolution holds the `PiResolution` it hands over, built in `tcd::build_resolution`.
- Input: the tile's top-left corner on the reference grid, and per component its sub-sampling factors and, per resolution, the resolution's top-left corner on its own grid (`trx0`, `try0`), its precinct exponents (PPx, PPy) and its precinct counts (B-16). Output: the whole sequence as a `Vec<PacketIndex>`, the precinct numbered in raster order within its resolution (B.6).
- LRCP and RLCP nest layer and resolution (in their order), then component, then precinct index, skipping a resolution a component does not have; resolution indices start at the NL·LL band for every component (B.12).
- RPCL, PCRL and CPRL are defined by a walk over every reference-grid point `(x, y)` of the tile: the next precinct of a component and resolution is taken where `y` is a multiple of `YRsiz · 2^(PPy + NL − r)`, or is the tile's top edge while `try0` is not a multiple of `2^PPy`, and likewise in `x`; Equation B-20 names the precinct. `packet_order` computes, for each precinct, the one `(x, y)` where that test first holds: the tile's edge for a first row or column cut by it, otherwise the precinct's start mapped to the reference grid. Sorting by `(r, y, x, i)`, `(y, x, i, r)` or `(i, y, x, r)` then gives the walk's sequence, with all layers of a precinct together, innermost. Why one point per precinct: a row `m` of precincts starts at `m · 2^PPy` on the resolution grid, so its reference-grid multiple is the only `y` of the walk that maps to it; when `try0` is not on a boundary, row 0 has no multiple inside the tile, and the tile's edge stands for it. OpenJPEG walks the grid in steps of the smallest precinct (`pi.c — opj_pi_next_rpcl`); the sort was chosen over that walk because it needs no step size and visits each precinct once, a judgement made with #5.
- A resolution with no precincts yields no packets (B.6); an empty precinct still has its packets.
- Coordinates are worked in `u128` and clamped to `u64`, so precinct exponents up to 15 with 32 levels cannot overflow.
- Input bound: the sequence is as long as layers × precincts; `tcd::decode_tile` refuses a tile whose count exceeds the body's byte count before building it or any precinct. `packet_order` charges the list and, for a position-led order, one sort key per precinct to the `Budget` it is given before allocating them at that size (see [allocation-limit](allocation-limit.md)).
- `ProgOrder` and its `from_u8` live in `types.rs`.

## Code
- `src/pi.rs — packet_order`, `start_on_grid`, `PiComponent`, `PiResolution`, `PacketIndex`
- `src/tcd.rs — read_packets` (the caller)
- `src/types.rs — ProgOrder`
- Tests: `tests/phase7_pi.rs` (sequences worked by hand from B.12.1: two components with different precinct footprints, and a tile edge at x = 3 cutting a precinct)

## Reference behaviour
- Sub-sampled components in the position-led orders: `sub_offset_rpcl.j2k`, `sub_offset_pcrl.j2k` (components 1×1, 2×2 and 4×2) and `sub_offset_cprl.j2k` (1×1, 2×2 and 3×2), with image and tile offsets and precincts that differ per resolution, decode equal to OpenJPEG; dropping `dx` / `dy` from `start_on_grid` turns them red (`tests/reference_fixtures.rs`, mutation run 2026-12-03).
- Every order decodes OpenJPEG 2.5.4's fixtures exactly: LRCP in all the older fixtures; `rgb_rlcp.j2k`; and `rgb_rpcl`, `rgb_pcrl`, `rgb_cprl.j2k`, three components on 13×11 tiles whose origins 13 and 26 are not precinct boundaries, with non-square precincts that differ per resolution, three layers (`tests/reference_fixtures.rs`, 2026-12-02); `tile_lossy.j2k` and `tile_override.j2k` add CPRL and RPCL on irreversible tiles.
- Mutations run 2026-12-02, each red: swapping two keys of any position-led order; taking a cut precinct at its aligned start instead of the tile's edge (red for PCRL and CPRL; RPCL keeps the same sequence, since every component then moves alike within one resolution); swapping PPx and PPy; reading LRCP as RLCP.

## Cross-cutting invariants
**None.**

## Blast radius
- [packet-coding](packet-coding.md) — the order here is the order packets are read in.
- [codestream-framing](codestream-framing.md) — COD's progression byte chooses the order; POC, which would change it within a tile, is refused there.
- [tile-pipeline](tile-pipeline.md) — precinct counts, exponents and resolution corners come from its partition.
- [tiling](tiling.md) — the tile's corner on the reference grid starts the position-led walk.

## Known holes / open
- Progression order changes (POC, B.12.2 and B.12.3) are not modelled and are refused.
- T.800 requires power-of-two sub-sampling for RPCL and PCRL; that is checked upstream, in `j2k::check_position_order` (see [codestream-framing](codestream-framing.md)), not here.
- `types.rs` also defines `J2K_MAXRLVLS`, `J2K_MAXBANDS` and `J2K_MAX_CBLK_SIZE`; nothing in `src/` enforces them.
