# bounded-work

## The fact
A decode's work is at most proportional to the bytes of its input plus the bytes charged to its limit, and an item of size zero counts as one: an empty component, a packet with no body, a volume that gives no packet. The allocation limit then bounds the time too, and a caller shortens a decode with a lower limit.

The rule is the maintainer's (2026-12-22, #9). It was chosen over a public work limit, whose unit and default nothing had measured; a stop signal from the caller, under which whether a file decodes would depend on the machine; charging work to the byte limit, which is defined as bytes allocated (kihyun1998/justpdf#466); and leaving time to the caller. What it leaves was accepted: an image that fills the limit with coded blocks can take minutes, about 1.5 to 5 at `i32::MAX` bytes, extrapolated from 40 to 144 ns per charged byte, not run.

`Budget` counts work beside bytes (`count_work`), with no limit on it. The counter is internal to the crate, and a budget still compares and prints by its bytes alone, so tests check work without a clock and the public API says nothing about it. A step is one item visited: a node of a tree, a resolution of a component, a packet listed, a code-block a packet reads a bit for. A sort of `n` items counts `n` × (⌊log2 n⌋ + 1).

## Why it is cross-cutting
A loop that visits something already built, once per item read, costs input × charged bytes and allocates nothing, so neither the limit nor a test of bytes sees it. Every such loop is local and looks bounded: each packet over its precinct's code-blocks, each volume over the tile's components, each tile over the main header's volumes. One that is not bounded is enough for a few hundred bytes to take seconds, while every other site still holds.

## Territories it holds in
- [packet-order](../territory/packet-order.md) — holds, and its work is counted: `pi::PacketOrder`, and `pi::SharedRaises` over the tiles that share the main header's coding.
- [packet-coding](../territory/packet-coding.md) — holds, and its work is counted: a packet visits only the code-blocks it reads a bit for (`t2::read_header`), and an empty packet none (`t2::read_bodies`).
- [codestream-framing](../territory/codestream-framing.md) — does not hold: `j2k::check_position_order` visits every component each time it is called, by `check_poc` for each change of a POC and by `check_coding` for each COD in a tile's header, and its work is not counted. A COD in each of 65 534 tiles of 16 384 components, 1 884 168 bytes, takes 1.6 s, and the same tiles without one 8 ms (release build, one run, 2026-12-22). Tracked for `check_poc`: #22.
- [jp2-container](../territory/jp2-container.md) — does not hold: `jp2::define_channels` visits the remaining descriptions at each swap, and its work is not counted. Tracked: #22.
- [allocation-limit](../territory/allocation-limit.md) — the bytes the rule is stated in, and `Budget`, which holds both counts.

The other stages count no work, so the counter is not a decode's whole work: a test on it speaks for the packet order and the packets alone.

## What a violation looks like
A short input that decodes, or is refused, after seconds or minutes with almost nothing charged. Before #20, 926 bytes (16 empty components, 65 535 layers, a POC of 100 volumes) took 2.4 s. Variants of the fixtures do not reach it: it takes two counts set high together.

A site that cannot bound its work without state charges that state as it allocates it. Work done before a charge that may be refused is bounded too, by what was charged before it.

## Discovery history
- With #7 and #12, 2026-12-07 and 2026-12-08, a tile's work was recorded as growing with volumes × components × resolutions, and left.
- With #9's review, 2026-12-22: the packets' visits to every code-block, the main header's POC walked again for every tile, and `check_poc` were found to share one cause, and the rule was set.
- With #20, 2026-12-22: the packet order. The tests in `src/j2k.rs` build each input in code and hold a whole decode to one step per byte (`many_layers_over_components_without_precincts_take_bounded_work`, `many_layers_and_volumes_take_bounded_work`, `volumes_that_give_no_packet_take_bounded_work`, `one_resolution_left_at_layer_0_takes_bounded_work`, `each_volume_finishing_one_more_component_takes_bounded_work`, `a_main_header_poc_over_many_tiles_takes_bounded_work`). With each read and each raise of a next layer counted as a step, every one of them failed before the change, at 1.05 to 129 steps a byte and, for the POC over 2 000 tiles in LRCP and RLCP, 11 721; only `many_layers_and_volumes_take_bounded_work` in the position-led orders already passed, at 0.01. After it they count at most 0.45.
- With #21, 2026-12-22: the packets. An empty packet went through every code-block of its precinct for a body, and one that is not empty down the inclusion tag tree from its root for each block not included yet. The tests in `src/j2k.rs` hold a whole decode to one step per byte and two per bit of its packets, since a code-block included before costs one bit and is visited in the header and again for the body. With each block and each tree node visited counted as a step, five failed before the change (release build): 65 535 empty packets over 16 384 blocks 1 073 856 525 steps, 131 085 after (`many_layers_of_empty_packets_take_bounded_work`); as many that include no block 10 737 385 485, 327 690 after (`many_layers_of_packets_that_include_no_block_take_bounded_work`); one block included among 16 384 over 200 layers 32 766 823, 13 466 after (`one_included_block_among_many_takes_bounded_work`); 1 024 blocks, one more included in each layer, 5 248 015, 2 236 819 after (`a_block_first_included_in_each_layer_takes_bounded_work`); and 65 534 empty packets over 16 384 blocks included before 1 074 003 981, 437 582 after (`many_layers_of_empty_packets_over_included_blocks_take_bounded_work`).

## Where it will recur
In any loop over a declared count, over a structure built earlier, or over the main header's data once per tile. Ask what each pass of it reads from the input or charges; where the answer is nothing, keep what the loop finds, or visit only what gives something. Count its steps through `Budget::count_work`, and test the count on an input built in code.
