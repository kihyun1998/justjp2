# input-bounded-sizes

## The fact
Every size or count the decoder reads from the input is checked where it is read, against T.800's range or against what holds it, and every structure the decoder allocates is charged to the decode's limit before it is allocated (see [allocation-limit](../territory/allocation-limit.md)) or bounded by the length of the input. A declared count is never used to size an allocation before that check, and what each tile keeps until every tile-part is read (its markers and its body) holds an entry only for what the input actually carries.

## Why it is cross-cutting
The sizes come from many places, each read by its own code: box lengths in the JP2 container, SIZ's image, tiles and components, each COD, each COC, QCC and RGN, each tile-part's `Psot`, the packets of a tile. One site that sizes an allocation by a declared count, or keeps a slot for every component in every tile, lets a short input allocate without bound, while every other site still holds and every test of well-formed input still passes. A sum of declared sizes must not overflow, or the limit it is compared against is bypassed; `Budget` saturates, so an overflowing sum is refused as `u64::MAX` bytes.

## Territories it holds in
- [jp2-container](../territory/jp2-container.md) — `jp2::box_content_len` checks each box length against its header and what holds it.
- [codestream-framing](../territory/codestream-framing.md) — `j2k::check_main_header` checks SIZ and the main COD; `j2k_decode_with_budget` charges the image's samples, summed with saturation, before anything is allocated for it; `read_tile_parts` checks each `Psot` and each tile-part COD; `read_per_component` keeps one map entry per COC, QCC or RGN read, and `component_coding` charges each component's coding record and precinct exponents; `marker::read_poc` keeps one `PocChange` per change read, a tile's tile-part POCs adding theirs, so a POC holds what its bytes carry (10 bytes per 7 read), and `tile_coding` charges the volumes it builds from them.
- [allocation-limit](../territory/allocation-limit.md) — every charge, and what is left uncounted.
- [tile-pipeline](../territory/tile-pipeline.md) — `tcd::decode_tile` compares a tile's packet count with its body length before any precinct is allocated, in a tile without POC, and charges each tile's records and buffers, a POC tile's packet list included.
- [error-model](../territory/error-model.md) — the list of what is allocated and what bounds each.

## What a violation looks like
A few kilobytes of input that make `decode` allocate hundreds of megabytes, or abort on a failed allocation, which `catch_unwind` does not catch, before it returns `InvalidData`; or a declared size that overflows a sum and passes the limit. Inputs built from valid fixtures by changing one byte rarely reach it: it takes a count set high in one place and many small segments repeating it.

## Discovery history
- With #6, 2026-12-03: the packet count was compared with the body length after the precincts had been allocated; a 2048×2048 stream with one precinct per sample now stops before them (`tests/allocation_bound.rs — a_precinct_per_sample_is_refused_before_the_precincts_are_allocated`).
- With #6's review, 2026-12-07: a tile-part QCC allocated a slot for every component in its tile, about 0.5 MiB a tile at 16 383 components, kept until every tile-part was read; the QCC markers are now a map with one entry per QCC read, and a QCC in every tile-part allocates 35.4 bytes per added input byte (`tile_part_qcc_markers_allocate_in_proportion_to_the_input`). The sample count summed in `u64` wrapped for four components of 2^62 samples each and passed the cap; it is now summed with `checked_add` (`tests/phase9_j2k.rs — a_sample_count_past_the_range_of_u64_is_refused`).

- With #7, 2026-12-07: the per-tile records sized by the component, resolution and precinct counts (`pi` resolutions, `tcd::Resolution`, precinct tables, `PrecinctBand` structs, tag-tree level lists, the packet list and the precinct sort keys) were bounded only by T.800's counts and by the body length, at about 1 400 bytes per input byte: a 590 KB stream of 16 384 components and 33 resolutions peaked at 821 MB. They are now charged to the limit, at exact capacity (`tests/allocation_bound.rs — the_records_of_every_component_resolution_and_precinct_are_counted`).
- With #12's review, 2026-12-08: a tile's POC volumes, charged at their count, were built through a `collect` over `Result`, and a POC's changes, read and joined over tile-parts, grew by doubling, up to twice what was charged or read; each now takes its exact capacity, and a POC of 1 025 changes allocates past the count only its 10 250 bytes of changes (`tests/allocation_bound.rs — a_poc_allocates_its_changes_and_volumes_at_the_size_counted`).

## Where it will recur
If a marker read later keeps per-component or per-tile data (PPM, PPT, PLT, TLM), a new structure is sized by a declared count, or a size is added to a sum or a product before a check, it is subject to this: charge it to the `Budget` before allocating it, at the capacity allocated. Decode time is not bounded the same way: [error-model](../territory/error-model.md) records that.
