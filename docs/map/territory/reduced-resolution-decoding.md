# reduced-resolution-decoding

## What it is
Decoding at a lower resolution by discarding the finest `reduce` wavelet levels and returning the lowest-frequency resolution that remains.

## Governing decisions
**None.**

## Design model
Read from the source and run, 2026-12-02.
- `lib::decode_with_reduce(data, reduce)` calls `decode_with_reduce_and_limit` with `DEFAULT_LIMIT`, which hands a JP2 file to `jp2::jp2_decode_with_budget`, which decodes its codestream with `j2k::j2k_decode_with_budget` and applies its JP2 header to the reduced image (a palette maps each reduced index sample, #14), and a J2K codestream to `j2k::j2k_decode_with_budget`. `j2k::j2k_decode_with_reduce` and `jp2::jp2_decode_with_reduce` call the same functions. `reduce == 0` is a full decode.
- Every tile-component returns its resolution `NL − reduce`, whose rectangle is the tile-component's divided by `2^reduce` with rounding up (`tcd::resolution_rect`, B-14). The tile decoder reads every packet, since later packets cannot be found without the earlier ones, but decodes only the code-blocks of resolutions `0 ..= NL − reduce`, places them in a buffer the size of that rectangle, dequantizes those bands on the irreversible path, and runs the inverse wavelet transform for `NL − reduce` levels over that rectangle (`tcd::decode_tile`). The colour transform and level shift follow on the reduced buffers. Under the decode's limit, the image's and each tile-component's sample buffers are charged at the reduced size, and the records of every resolution, the discarded ones included, in full (see [allocation-limit](allocation-limit.md)).
- Each component of the image is the image's component rectangle divided by `2^reduce` with rounding up, and each tile is placed at its reduced rectangle (`j2k::reduced`, see [tiling](tiling.md)); the image area is divided the same way.
- A `reduce` above a tile's decomposition levels is `InvalidData`, the request having no resolution to return; where a COC gives components different levels, a `reduce` above any one component's is (`reduce_beyond_the_levels_of_any_component_is_invalid`, on `coc.j2k`, whose component 2 has one level). OpenJPEG 2.5.4 refuses the same case (`opj_decompress -r 6` on the six-resolution `multi_res.j2k` fails to read the header, 2026-12-02); `reduce` equal to NL returns the NL·LL band.

## Code
- `src/lib.rs — decode_with_reduce`, `decode_with_reduce_and_limit`
- `src/j2k.rs — j2k_decode_with_budget`, `reduced`
- `src/jp2.rs — jp2_decode_with_reduce`, `jp2_decode_with_budget`
- `src/tcd.rs — decode_tile`, `decode_code_blocks`, `dequantize`
- Tests: `tests/reference_fixtures.rs — reduced_resolution_equals_the_reference`, `irreversible_reduced_resolution_is_within_the_bound`, `jp2_module_decodes_equal_the_reference`; `tests/phase9_j2k.rs — reduce_beyond_the_decomposition_levels_is_invalid`; `tests/phase11_api.rs — reduced_resolution_sizes_round_up`

## Reference behaviour
- Equal sample for sample to `opj_decompress -r` output (OpenJPEG 2.5.4, 2026-12-02): `multi_res.j2k` at 1 and 3, `tile_odd.j2k` (odd tile origins) at 1 and 2, `rgb_lossless.j2k` (RCT) at 1, `gray_lossless.j2k` and `gray_lossless.jp2` at 1; and, although the test allows the irreversible bound, `rgb_lossy.j2k` (ICT) and `tile_lossy.j2k` at 1, every sample equal.
- Mutations run 2026-12-02, each red: rounding the reduced rectangles down; ignoring `reduce` for JP2; running the 9/7 inverse one level short.
- `coc.j2k` at reduce 1, its components at 2, 4 and 1 levels, equals the OpenJPEG library's output (`components_coded_differently`, 2026-12-08). Sub-sampled and offset components are reduced on their own grids: `sub_420.j2k`, `sub_offset_rpcl.j2k` and `offset_gray.j2k` at reduce 1 equal the OpenJPEG library's output (`tests/reference_fixtures.rs — reduced_sub_sampled_and_offset_components`, 2026-12-03) on the rectangle B-14 gives. Where a component's origin is odd, OpenJPEG 2.5.4 makes it one column or row larger, `ceil((x1 − x0) / 2^r)` (`image.c — opj_image_comp_header_update`), and leaves that column or row 0, since no tile's reduced rectangle reaches it; the test checks the surplus is 0. T.800 decides, so this crate returns the B-14 size: `offset_gray` at reduce 1 is 30×22 here and 31×23 from OpenJPEG.

## Cross-cutting invariants
- [subband-layout](../invariant/subband-layout.md) — the reduced decode keeps the layout's top-left `w(NL−reduce) × h(NL−reduce)` region and gives it its own stride.

## Blast radius
- [wavelet-transform](wavelet-transform.md) — the inverse is called on the reduced rectangle with fewer levels; it walks resolutions by `tcd::resolution_rect` of that rectangle, which equals the full one's for every level kept.
- [tiling](tiling.md) — per-tile rounding up of origin and size must tile the reduced image without gaps; `tile_odd.j2k` is the case where a floor would break.
- [colour-transform](colour-transform.md) — the inverse colour transform runs on the reduced buffers.
- [region-decoding](region-decoding.md) — a region is still cropped from a full decode.

## Known holes / open
- Packets of the discarded resolutions are still read and their code-blocks' bytes kept; only their block decoding is skipped.
