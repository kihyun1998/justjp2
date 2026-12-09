# Reference fixtures

`tests/reference_fixtures.rs` decodes each `.j2k` and `.jp2` file here with `justjp2::decode`, and some also with `justjp2::decode_with_reduce`, and compares every sample with the file OpenJPEG's decoder wrote for it. `tests/phase11_compat.rs` reads the same `.j2k` files' main headers.

| Fixture | Source | Reference output | What it is | Compared |
|---|---|---|---|---|
| `gray_lossless.j2k` | `src_gray_29x23.pgm` | `gray_lossless.pgm` | 1 component, 8-bit, single tile, 5/3 reversible, 3 resolutions | exactly |
| `rgb_lossless.j2k` | `src_rgb_29x23.ppm` | `rgb_lossless.ppm` | 3 components, 8-bit, single tile, 5/3 reversible with RCT, 3 resolutions | exactly |
| `gray_lossy.j2k` | `src_gray_29x23.pgm` | `gray_lossy.pgm` | as `gray_lossless`, 9/7 irreversible, rate 4:1 | within 1 |
| `rgb_lossy.j2k` | `src_rgb_29x23.ppm` | `rgb_lossy.ppm` | as `rgb_lossless`, 9/7 irreversible with ICT, rate 4:1 | within 1 |
| `multi_tile.j2k` | `src_gray_61x45.pgm` | `multi_tile.pgm` | 1 component, 8-bit, 32×32 tiles (2×2, the right and bottom ones partial), 5/3 reversible, 3 resolutions | exactly |
| `multi_res.j2k` | `src_gray_61x45.pgm` | `multi_res.pgm` | 1 component, 8-bit, single tile, 5/3 reversible, 6 resolutions | exactly |
| `gray_layers.j2k` | `src_gray_61x45.pgm` | `gray_layers.pgm` | 1 component, 8-bit, single tile, 5/3 reversible, 4 resolutions, 16×16 code-blocks, 3 quality layers | exactly |
| `rgb_layers.j2k` | `src_rgb_29x23.ppm` | `rgb_layers.ppm` | 3 components, 8-bit, single tile, 5/3 reversible with RCT, 3 resolutions, 8×4 code-blocks, 3 quality layers | exactly |
| `gray_lossless.jp2` | `src_gray_29x23.pgm` | `gray_lossless.pgm` | as `gray_lossless.j2k`, in a JP2 file | exactly |
| `rgb_rlcp.j2k` | `src_rgb_29x23.ppm` | `rgb_rlcp.ppm` | as `rgb_layers` with 64×64 code-blocks, RLCP, precincts 16×16 at the finest resolution, halved below | exactly |
| `rgb_rpcl.j2k`, `rgb_pcrl.j2k`, `rgb_cprl.j2k` | `src_rgb_29x23.ppm` | `rgb_rpcl.ppm`, `rgb_pcrl.ppm`, `rgb_cprl.ppm` | 3 components with RCT, 13×11 tiles (3×3, origins 13 and 26 not on a precinct boundary), 3 resolutions, precincts 16×8, 8×16 and 8×8 from the finest resolution down, 3 layers, in RPCL, PCRL and CPRL | exactly |
| `sop_eph.j2k` | `src_rgb_29x23.ppm` | `sop_eph.ppm` | as `rgb_rlcp` in LRCP with default precincts, an SOP marker before each packet and an EPH marker after each header | exactly |
| `tile_parts.j2k` | `src_gray_61x45.pgm` | `tile_parts.pgm` | as `multi_tile`, each tile in 3 tile-parts, one per resolution | exactly |
| `tile_odd.j2k` | `src_gray_61x45.pgm` | `tile_odd.pgm` | 1 component, 23×19 tiles (3×3, origins 23, 46, 19 and 38), 3 resolutions | exactly |
| `style_1.j2k` … `style_63.j2k` | `src_gray_61x45.pgm` | `style_1.pgm` … `style_63.pgm` | 1 component, single tile, 3 resolutions, 16×16 code-blocks, 3 layers, the code-block style flag of the name: 1 bypass, 2 reset, 4 termination on each pass, 8 vertically causal contexts, 16 predictable termination, 32 segmentation symbols, 63 all six | exactly |
| `termall.j2k` | `src_gray_61x45.pgm` | `style_4.pgm` | 1 component, single tile, 3 resolutions, 8×8 code-blocks, one layer, bypass and termination on each pass, so that one packet header gives 630 codeword segments; `opj_decompress` writes for it the file it writes for `style_4.j2k`, so that file is its reference | exactly |
| `tile_lossy.j2k` | `src_gray_61x45.pgm` | `tile_lossy.pgm` | 1 component, 32×32 tiles, 9/7 irreversible, 3 resolutions, 2 layers (rates 8:1 and 4:1), CPRL, precincts 16×16 halved below, bypass and termination on each pass | within 1 |
| `tile_odd_lossy.j2k` | `src_gray_61x45.pgm` | `tile_odd_lossy.pgm` | as `tile_odd`, 9/7 irreversible, rate 4:1 | within 1 |
| `tile_override.j2k` | `src_gray_61x45.pgm` | `tile_override.pgm` | 32×32 tiles; tiles 0 and 3 as `multi_tile`, tiles 1 and 2 from a 9/7 stream (2 resolutions, rate 3:1, RPCL, 16×16 code-blocks, precincts, SOP and EPH) whose COD and QCD sit in their tile-part headers | within 1 |
| `roi.j2k` | `src_gray_61x45.pgm` | `roi.pgm` | 1 component, 9/7 irreversible, 3 resolutions, 16×16 code-blocks, 2 layers (rates 8:1 and 4:1), an RGN with a Maxshift value of 5 | within 1 |
| `poc_tiles.j2k` | `src_rgb_29x23.ppm` | `poc_tiles.ppm` | as `rgb_rpcl` in LRCP with precincts 16×16 halved below; tile 0 has a POC in its first tile-part header: PCRL over resolution 0, CPRL over resolutions 1–2 of component 0, RLCP over resolutions 1–2 of components 1–2, each in a tile-part of its own | exactly |
| `poc_main.j2k` | `src_rgb_29x23.ppm` | `poc_main.ppm` | as `rgb_layers` with 64×64 code-blocks and precincts 16×16 halved below, single tile; a POC in the main header: RPCL over resolutions 0–1, LRCP over resolution 2, each in a tile-part of its own | exactly |
| `poc_overlap.j2k` | `src_rgb_29x23.ppm` | `poc_overlap.ppm` | as `rgb_layers` with 64×64 code-blocks, single tile, in two tile-parts: the first's POC gives RLCP over layers 0–1 of resolutions 0–1, the second's CPRL over component 0 and LRCP over everything, each volume skipping the packets earlier ones gave | exactly |
| `poc_incomplete.j2k` | `src_rgb_29x23.ppm` | `poc_incomplete.ppm` | as `poc_main`, single tile, in two tile-parts: the first's header has a POC whose volumes overlap, LRCP over layer 0, then LRCP over every layer; the first's body holds the first volume's packets alone and the second's is empty, so the second volume is incomplete (B.12.3). The reference is `opj_decompress`'s, not the source | exactly |
| `ppm.j2k` | `src_gray_61x45.pgm` | `tile_parts.pgm` | as `multi_tile` with 3 quality layers, each tile in 3 tile-parts, one per layer; the packet headers in 9 PPM segments in the main header, written out of Zppm order, entries running across segments; no SOP or EPH | exactly |
| `ppm_interleaved.j2k` | `src_gray_61x45.pgm` | `tile_parts.pgm` | as `ppm`, the tile-parts interleaved (tile-part 0 of each tile, then 1, then 2) and the PPM entries in that order. The reference is the source: `opj_decompress` fails on it | exactly |
| `ppt.j2k` | `src_rgb_29x23.ppm` | `sop_eph.ppm` | `sop_eph`'s tile in 3 tile-parts, one per layer, its packet headers in two PPT segments per tile-part header, written out of Zppt order, the first header also holding the first two headers of the second tile-part; SOP before each body and EPH after each header | exactly |
| `ppt_tiles.j2k` | `src_gray_61x45.pgm` | `tile_override.pgm` | `tile_override`'s tiles 1 and 2 each in 2 tile-parts, their packet headers in PPT segments as in `ppt`; tiles 0 and 3 as they were, their headers in their data | within 1 |
| `ppt_poc.j2k` | `src_rgb_29x23.ppm` | `ppt_poc.ppm` | as `poc_incomplete`, written with SOP and EPH, then its tile in 2 tile-parts, its packet headers in PPT segments as in `ppt`, and SOP and EPH dropped; the headers end after the first volume's packets. The reference is `opj_decompress`'s, not the source | exactly |
| `palette.jp2` | `gray_lossless.j2k` | `palette_0.pgx` … `palette_2.pgx` | `gray_lossless.j2k` in a JP2 file whose header maps its one component through a palette of 256 entries and three columns of 8, 8 and 10 bits, sRGB | exactly |
| `cdef_alpha.jp2` | RGBA BMP from `gen_jp2_boxes.py rgba`: `src_rgb_29x23.ppm`'s samples and an alpha ramp | `cdef_alpha_0.pgx` … `cdef_alpha_3.pgx` | 4 components, 8-bit, 5/3 reversible with RCT on the first three, 3 resolutions, sRGB, a channel definition marking component 3 as opacity | exactly |
| `cdef_order.jp2` | as `cdef_alpha` | `cdef_order_0.pgx` … `cdef_order_3.pgx` | as `cdef_alpha` with no colour transform, its channel definition rewritten to opacity, blue, green, red, so the colours come back in reverse order | exactly |

Reduced-resolution references, written by `opj_decompress -r`:

| Fixture | Reduce | Reference output | Compared |
|---|---|---|---|
| `multi_res.j2k` | 1, 3 | `multi_res_r1.pgm`, `multi_res_r3.pgm` | exactly |
| `tile_odd.j2k` | 1, 2 | `tile_odd_r1.pgm`, `tile_odd_r2.pgm` | exactly |
| `rgb_lossless.j2k` | 1 | `rgb_lossless_r1.ppm` | exactly |
| `gray_lossless.j2k`, `gray_lossless.jp2` | 1 | `gray_lossless_r1.pgm` | exactly |
| `rgb_lossy.j2k` | 1 | `rgb_lossy_r1.ppm` | within 1 |
| `tile_lossy.j2k` | 1 | `tile_lossy_r1.pgm` | within 1 |

Every coding parameter the table does not name is `opj_compress`'s default, as each file's COD segment and tile-parts show: one quality layer and 64×64 code-blocks unless the table says otherwise, LRCP, default precincts, no SOP or EPH, no code-block style flags, one tile-part per tile. The `_layers` fixtures exist to reach several code-blocks per sub-band and several layers; their last layer is lossless, as is that of every other fixture with layers but `tile_lossy`. The `style_` fixtures use 16×16 code-blocks and layers so that codeword segments run across packets and each block has four stripes. The bound for the irreversible fixtures is explained in `docs/map/territory/reference-comparison.md`.

For the reversible fixtures the full-resolution reference output is sample for sample equal to the source; `reversible_references_equal_their_sources` checks it. `opj_decompress` writes the same bytes for `gray_lossless.jp2` as for `gray_lossless.j2k`, at full resolution and with `-r 1` (compared 2026-12-02), so the JP2 fixture shares `gray_lossless.pgm` and `gray_lossless_r1.pgm`.

`opj_compress` writes no COD or QCD in a tile-part header, so `gen_tile_override.py` (Python 3.12.0, no dependencies) splices `tile_override.j2k` from two encodings of the same image on the same tile grid: the main header and tiles 0 and 3 come from the first, tiles 1 and 2 from the second with its main-header COD and QCD inserted after their SOT and their `Psot` grown to match. `opj_decompress` returns, for each tile, the samples it returns for that tile when decoding its source stream alone (compared 2026-12-02); the two source streams are not kept.

`opj_compress -POC` writes the POC in the first tile-part header of the tile it names, and one tile-part per volume (`lib/openjp2/j2k.c — opj_j2k_write_first_tile_part`, read from the source; measured on these files). It gives every tile the first entries of the list whatever tile they name (`opj_j2k_setup_encoder` reads `parameters->POC[numpocs_tile]`), so only tile 0 (`T1`) is given one. Given volumes that overlap, it writes the first volume's packets alone (measured in `docs/map/territory/codestream-framing.md`), which is how `poc_incomplete.j2k` is made, so `gen_poc.py` (Python 3.12.0, reading segments and writing tile-parts with `gen_tile_override.py`'s) makes `poc_overlap.j2k` instead: it takes a single-tile LRCP stream with an SOP marker before each packet and one precinct per resolution of each component, drops the SOP markers, orders the packets by the volumes as T.800 B.12.2 has them, and writes them in two tile-parts, each with the POC of its volumes. `opj_decompress` decodes the result, and the other two, to the source exactly (2026-12-08). `gen_poc.py main` moves `poc_main.j2k`'s POC from its first tile-part header to the main header.

`opj_compress` writes no PPM or PPT, so `gen_packed.py` (Python 3.12.0, reading segments and writing tile-parts with `gen_tile_override.py`'s) moves the packet headers of a stream with an SOP marker before each packet and an EPH marker after each header into them. It finds each header by those markers, since a packet header cannot hold `0xFF91` or `0xFF92` (B.10.1 stuffs a 0 bit after every `0xFF`) and a code-block's bytes cannot hold them either (C.2.6 and D.6 stuff a 0 bit after every `0xFF` too, and D.4 keeps termination from writing `0xFF90` to `0xFFFF`). `gen_packed.py ppm` writes each tile-part's headers as one PPM entry, in codestream order, cuts the series into segments after a packet header once a segment holds five or more items, and writes the segments with even Zppm first; it drops the SOP and EPH markers and clears their COD bits. `interleave` reorders the tile-parts first. `gen_packed.py ppt <tiles> <parts>` splits each named tile's packets into that many tile-parts, gives the first tile-part header the first two headers of the second tile-part besides its own, puts each header's headers in two PPT segments numbered across the tile (OpenJPEG 2.5.4 refuses a Zppt repeated within a tile, though A.7.5 counts them within one header) and written last first, and keeps the SOP and EPH markers unless `bare` is given. OpenJPEG decodes `ppm.j2k`, `ppt.j2k` and `ppt_tiles.j2k` to their references, and `ppt_poc.j2k` to the output it gives for the same stream with its SOP and EPH dropped and its headers left in its data (compared 2026-12-08). It fails on `ppm_interleaved.j2k`: it reads the PPM headers from the front tile after tile rather than one entry per tile-part (`lib/openjp2/j2k.c — opj_j2k_merge_ppm`, `lib/openjp2/t2.c — opj_t2_read_packet_header`), and decodes the same stream with its headers left in its data to its source. With EPH, OpenJPEG refuses the `-POC` stream `ppt_poc.j2k` comes from ("Not enough space for required EPH marker"), hence `bare`.

## Sub-sampled, offset and mixed-depth fixtures

`tests/reference_fixtures.rs` compares these with the PGX files (one per component, `<name>_<c>.pgx`, or `<name>_r<reduce>_<c>.pgx` at a reduced resolution) that `gen_components` wrote by decoding each with the OpenJPEG library, and checks each component's position and size against T.800 B-1 and B-14 computed by hand for the SIZ below. Every fixture is a single layer with 64×64 code-blocks, LRCP unless named otherwise, 3 resolutions, no colour transform.

| Fixture | Reference grid (XOsiz, YOsiz)–(Xsiz, Ysiz) | Tiles (XTOsiz, YTOsiz), XTsiz×YTsiz | Components (XRsiz×YRsiz, depth, sign) | Coding | Compared |
|---|---|---|---|---|---|
| `sub_420.j2k` | (0, 0)–(29, 23) | one tile | 1×1, 2×2, 2×2; 8 unsigned | 5/3 | exactly, and at reduce 1 |
| `sub_420_lossy.j2k` | (0, 0)–(29, 23) | one tile | as `sub_420` | 9/7, rate 4:1 | within 1 |
| `sub_offset_rpcl.j2k`, `sub_offset_pcrl.j2k` | (5, 3)–(66, 48) | (3, 1), 16×16 (4×3) | 1×1, 2×2, 4×2; 8 unsigned | 5/3, precincts 16×8, 8×8 and 4×4 from the finest resolution down, in RPCL and PCRL | exactly; `rpcl` also at reduce 1 |
| `sub_offset_cprl.j2k` | (5, 3)–(66, 48) | (3, 1), 16×16 (4×3) | 1×1, 2×2, 3×2; 8 unsigned | as `sub_offset_rpcl`, in CPRL | exactly |
| `offset_gray.j2k` | (7, 5)–(68, 50) | (2, 3), 23×19 (3×3) | 1×1; 8 unsigned | 5/3 | exactly, and at reduce 1 |
| `depths.j2k` | (0, 0)–(29, 23) | one tile | 1×1 12 unsigned, 1×1 8 signed, 2×1 4 unsigned, 1×2 16 signed | 5/3; OpenJPEG writes a QCC for components 1 to 3 | exactly |
| `coc.j2k` | (0, 0)–(29, 23) | one tile | 1×1, 1×1, 1×1; 8 unsigned | component 0 as COD gives it: 5/3, 3 resolutions, 64×64 code-blocks; a COC for component 1: 5/3, 5 resolutions, 16×16 code-blocks, bypass and vertically causal contexts, precincts 4×4, 4×8, 8×4, 8×8 and 8×16 from the coarsest resolution up; a COC for component 2: 9/7, 2 resolutions, 8×4 code-blocks; a QCC for each | components 0 and 1 exactly, 2 within 1; also at reduce 1 |

`opj_compress` cannot write these: its PNM reader gives every component the sub-sampling of `-s`, and its raw reader makes each component `w`×`h` while reading only `w·h / (dx·dy)` samples into it, with no regard to the image offset (`bin/jp2/convert.c — pnmtoimage`, `rawtoimage_common`, read from the source, not run), so `gen_components.c` (C, against the OpenJPEG library built below) builds each image with T.800 B-1's component rectangles and encodes it. `opj_decompress` cannot write their references either ([reference-comparison](../../docs/map/territory/reference-comparison.md) says why), so `gen_components <name> <reduce>` decodes through the library and writes PGX with no colour step.

OpenJPEG's library gives every component the coding of `opj_cparameters_t` and has no call to set one component's, so for `coc.j2k` `gen_components.c` sets the tile's per-component coding (`opj_tccp_t`) between `opj_setup_encoder` and `opj_start_compress`. OpenJPEG 2.5.4 then writes a COC for each component whose coding differs from component 0's, sized for that component but filled with component 0's SPcoc (`lib/openjp2/j2k.c — opj_j2k_write_coc_in_memory` passes component 0 to `opj_j2k_write_SPCod_SPCoc`), so the generator rewrites each COC's SPcoc in place from the coding it set; the lengths are already right. The library decodes the result with each component's own coding: its PGX output equals the source samples for components 0 and 1, and is within 1 of them for component 2 (checked against `gen_components.c — sample` in Python, 2026-12-08).

`offset_gray_r1_0.pgx` and `sub_offset_rpcl_r1_0.pgx` are a column and a row larger than T.800 B-14 gives; [reduced-resolution-decoding](../../docs/map/territory/reduced-resolution-decoding.md) says why and how the test treats it.

## Region-of-interest fixtures

`opj_compress -ROI c=0,U=5` writes an RGN marker segment but scales no coefficient: its encoder never reads the shift (`grep roishift lib/openjp2/*.c` finds it only in the RGN writer, the decoder and the setup), while its decoder, as T.800 H.1 has it, starts the shift's bit-planes higher and scales back. So `roi.j2k` decodes to the same image with its RGN removed (compared with `opj_decompress`, 2026-12-08): it checks that the shift is applied consistently on both sides, not that background coefficients are kept.

`roi_maxshift.j2k` carries a real Maxshift region, as T.800 H.2 encodes one: 29×23, one 8-bit signed component, the reversible 5/3 with no decomposition level (so each coefficient is a sample), 4×4 code-blocks, a region from (8, 4) to (20, 16) whose samples are scaled up by 2^7, and a background below 2^7 around it; the code-blocks left of column 8 hold only background below 64, so their zero bit-planes exceed Mb. `gen_roi_maxshift.py` (Python 3.12.0, reading the codestream's segments with `gen_tile_override.py`'s `segments`) writes the source as a 15-bit PGX, `opj_compress` encodes it, and the script splices the result: SIZ's precision becomes 8, QCD's exponent drops by 7, so that Mb + 7 equals the encoded Mb (H-3), and an RGN with the value 7 goes before the first SOT. Its reference, `roi_maxshift_0.pgx`, is the source the script scaled, written by the script: the samples H.1 gives back. OpenJPEG 2.5.4 decodes the 171 background samples of magnitude 65 to 127 as 0 and the other 496 as the reference has them, since it takes a doubled magnitude of 2^7 or more for a region coefficient where H.1 takes the coefficient itself (`lib/openjp2/t1.c — opj_t1_clbl_decode_processor`, measured 2026-12-08).

## Tool

OpenJPEG 2.5.4, from the `vendor/openjpeg` submodule at `d33cbecc` (`git describe`: `v2.5.4-7`), built on Windows 11 x86-64 with TDM-GCC 10.3.0 and without CMake. `opj_config.h` defines `OPJ_VERSION_MAJOR 2`, `OPJ_VERSION_MINOR 5`, `OPJ_VERSION_BUILD 4`; `opj_config_private.h` defines `OPJ_PACKAGE_VERSION "2.5.4"`, `OPJ_HAVE_MALLOC_H` and `OPJ_HAVE__ALIGNED_MALLOC`; `opj_apps_config.h` only includes `opj_config_private.h`. With those three in `cfg/` and `S` set to `vendor/openjpeg/src`:

```sh
LIB="thread bio cio dwt event ht_dec image invert j2k jp2 mct mqc openjpeg opj_clock pi t1 t2 tcd tgt function_list opj_malloc sparse_array"
LIBSRC=$(for f in $LIB; do echo $S/lib/openjp2/$f.c; done)
COMMON="$S/bin/jp2/convert.c $S/bin/jp2/convertbmp.c $S/bin/jp2/index.c $S/bin/common/color.c $S/bin/common/opj_getopt.c"
for exe in opj_compress opj_decompress; do
  gcc -O2 -DOPJ_STATIC -Icfg -I$S/lib/openjp2 -I$S/bin/common -I$S/bin/jp2 \
    $S/bin/jp2/$exe.c $COMMON $LIBSRC -lm -o $exe.exe
done
```

The generator is built from the same sources, without the two programs' `bin/` files:

```sh
gcc -O2 -DOPJ_STATIC -Icfg -I$S/lib/openjp2 gen_components.c $LIBSRC -lm -o gen_components.exe
```

Whether a CMake build of the same commit writes byte-identical files was not checked. The irreversible fixtures and their reference outputs go through floating point, so another compiler or flags may change them.

## Commands

Run in this folder, with `opj_compress` and `opj_decompress` on the path. The sources come from `gen_sources.py` (Python 3.12.0).

```sh
python gen_sources.py

opj_compress -i src_gray_29x23.pgm -o gray_lossless.j2k -n 3
opj_compress -i src_rgb_29x23.ppm  -o rgb_lossless.j2k  -n 3
opj_compress -i src_gray_29x23.pgm -o gray_lossy.j2k    -n 3 -I -r 4
opj_compress -i src_rgb_29x23.ppm  -o rgb_lossy.j2k     -n 3 -I -r 4
opj_compress -i src_gray_61x45.pgm -o multi_tile.j2k    -n 3 -t 32,32
opj_compress -i src_gray_61x45.pgm -o multi_res.j2k     -n 6
opj_compress -i src_gray_61x45.pgm -o gray_layers.j2k   -n 4 -b 16,16 -r 20,10,1
opj_compress -i src_rgb_29x23.ppm  -o rgb_layers.j2k    -n 3 -b 8,4 -r 8,3,1
opj_compress -i src_gray_29x23.pgm -o gray_lossless.jp2 -n 3

for f in gray_lossless gray_lossy multi_tile multi_res gray_layers; do opj_decompress -i $f.j2k -o $f.pgm; done
for f in rgb_lossless rgb_lossy rgb_layers; do opj_decompress -i $f.j2k -o $f.ppm; done

opj_compress -i src_rgb_29x23.ppm  -o rgb_rlcp.j2k   -n 3 -p RLCP -c [16,16] -r 8,3,1
opj_compress -i src_rgb_29x23.ppm  -o rgb_rpcl.j2k   -n 3 -t 13,11 -p RPCL -c [16,8],[8,16],[8,8] -r 8,3,1
opj_compress -i src_rgb_29x23.ppm  -o rgb_pcrl.j2k   -n 3 -t 13,11 -p PCRL -c [16,8],[8,16],[8,8] -r 8,3,1
opj_compress -i src_rgb_29x23.ppm  -o rgb_cprl.j2k   -n 3 -t 13,11 -p CPRL -c [16,8],[8,16],[8,8] -r 8,3,1
opj_compress -i src_rgb_29x23.ppm  -o sop_eph.j2k    -n 3 -SOP -EPH -r 8,3,1
opj_compress -i src_gray_61x45.pgm -o tile_parts.j2k -n 3 -t 32,32 -TP R
opj_compress -i src_gray_61x45.pgm -o tile_odd.j2k   -n 3 -t 23,19
for m in 1 2 4 8 16 32 63; do
  opj_compress -i src_gray_61x45.pgm -o style_$m.j2k -n 3 -b 16,16 -r 20,10,1 -M $m
done
opj_compress -i src_gray_61x45.pgm -o termall.j2k -n 3 -b 8,8 -M 5
opj_compress -i src_gray_61x45.pgm -o tile_lossy.j2k -n 3 -t 32,32 -I -r 8,4 -p CPRL -c [16,16] -M 5
opj_compress -i src_gray_61x45.pgm -o tile_odd_lossy.j2k -n 3 -t 23,19 -I -r 4
opj_compress -i src_gray_61x45.pgm -o override_a.j2k -n 3 -t 32,32
opj_compress -i src_gray_61x45.pgm -o override_b.j2k -n 2 -t 32,32 -I -r 3 -p RPCL -b 16,16 -c [16,16] -SOP -EPH
python gen_tile_override.py override_a.j2k override_b.j2k tile_override.j2k 1,2
rm override_a.j2k override_b.j2k

for f in tile_parts tile_odd tile_lossy tile_odd_lossy tile_override style_1 style_2 style_4 style_8 style_16 style_32 style_63; do
  opj_decompress -i $f.j2k -o $f.pgm
done
for f in rgb_rlcp rgb_rpcl rgb_pcrl rgb_cprl sop_eph; do opj_decompress -i $f.j2k -o $f.ppm; done
opj_decompress -i multi_res.j2k     -o multi_res_r1.pgm     -r 1
opj_decompress -i multi_res.j2k     -o multi_res_r3.pgm     -r 3
opj_decompress -i tile_odd.j2k      -o tile_odd_r1.pgm      -r 1
opj_decompress -i tile_odd.j2k      -o tile_odd_r2.pgm      -r 2
opj_decompress -i rgb_lossless.j2k  -o rgb_lossless_r1.ppm  -r 1
opj_decompress -i gray_lossless.j2k -o gray_lossless_r1.pgm -r 1
opj_decompress -i rgb_lossy.j2k     -o rgb_lossy_r1.ppm     -r 1
opj_decompress -i tile_lossy.j2k    -o tile_lossy_r1.pgm    -r 1

opj_compress -i src_rgb_29x23.ppm -o poc_tiles.j2k -n 3 -t 13,11 -c [16,16],[8,8] -r 8,3,1   -POC T1=0,0,3,1,3,PCRL/T1=1,0,3,3,1,CPRL/T1=1,1,3,3,3,RLCP
opj_compress -i src_rgb_29x23.ppm -o poc_tile_part.j2k -n 3 -c [16,16],[8,8] -r 8,3,1   -POC T1=0,0,3,2,3,RPCL/T1=2,0,3,3,3,LRCP
python -B gen_poc.py main poc_tile_part.j2k poc_main.j2k
opj_compress -i src_rgb_29x23.ppm -o poc_sop.j2k -n 3 -r 8,3,1 -SOP
python -B gen_poc.py reorder poc_sop.j2k poc_overlap.j2k
rm poc_tile_part.j2k poc_sop.j2k
opj_compress -i src_rgb_29x23.ppm -o poc_incomplete.j2k -n 3 -c [16,16],[8,8] -r 8,3,1   -POC T1=0,0,1,3,3,LRCP/T1=0,0,3,3,3,LRCP
for f in poc_tiles poc_main poc_overlap poc_incomplete; do opj_decompress -i $f.j2k -o $f.ppm; done

opj_compress -i src_gray_61x45.pgm -o ppm_source.j2k -n 3 -t 32,32 -TP L -r 20,10,1 -SOP -EPH
python -B gen_packed.py ppm ppm_source.j2k ppm.j2k
python -B gen_packed.py ppm ppm_source.j2k ppm_interleaved.j2k interleave
python -B gen_packed.py ppt sop_eph.j2k ppt.j2k 0 3
python -B gen_packed.py ppt tile_override.j2k ppt_tiles.j2k 1,2 2
opj_compress -i src_rgb_29x23.ppm -o poc_sop_eph.j2k -n 3 -c [16,16],[8,8] -r 8,3,1 -SOP -EPH   -POC T1=0,0,1,3,3,LRCP/T1=0,0,3,3,3,LRCP
python -B gen_packed.py ppt poc_sop_eph.j2k ppt_poc.j2k 0 2 bare
opj_decompress -i ppt_poc.j2k -o ppt_poc.ppm
rm ppm_source.j2k poc_sop_eph.j2k
```

`-n` is the number of resolutions (decomposition levels plus one), `-I` selects the 9/7 irreversible transform, `-r 4` asks for a 4:1 compression ratio (a list gives one ratio per layer, `1` meaning lossless), `-b` sets the code-block size, and `-t` sets the tile size. `-p` sets the progression order, `-POC T<tile + 1>=<RSpoc>,<CSpoc>,<LYEpoc>,<REpoc>,<CEpoc>,<order>` the volumes of a POC, `-c` the precinct sizes from the finest resolution down (the last one halved for the resolutions left), `-TP R` one tile-part per resolution and `-TP L` one per layer, `-SOP` and `-EPH` the markers, and `-M` the code-block style flags as a sum. For `opj_decompress`, `-r` is the number of resolution levels to discard. With three components `opj_compress` turns the colour transform on by default.

The sub-sampled, offset and mixed-depth fixtures and their references, with `gen_components` on the path:

```sh
gen_components
for f in sub_420 sub_420_lossy sub_offset_rpcl sub_offset_pcrl sub_offset_cprl offset_gray depths coc; do
  gen_components $f 0
done
for f in sub_420 sub_offset_rpcl offset_gray coc; do gen_components $f 1; done
```

The region-of-interest fixtures:

```sh
opj_compress -i src_gray_61x45.pgm -o roi.j2k -n 3 -I -r 8,4 -b 16,16 -ROI c=0,U=5
opj_decompress -i roi.j2k -o roi.pgm
python -B gen_roi_maxshift.py source src_roi_29x23.pgx
opj_compress -i src_roi_29x23.pgx -o roi_scaled.j2k -n 1 -b 4,4
python -B gen_roi_maxshift.py splice roi_scaled.j2k roi_maxshift.j2k roi_maxshift_0.pgx
rm src_roi_29x23.pgx roi_scaled.j2k
```

The JP2 fixtures with palette and channel definition boxes. OpenJPEG's encoder writes no palette, so `gen_jp2_boxes.py` (Python 3.12.0, no dependencies) wraps `gray_lossless.j2k` in a JP2 file of its own; it writes the channel definition `opj_compress` makes for an RGBA BMP (`bin/jp2/convertbmp.c` marks a fourth component as alpha, and `jp2.c — opj_jp2_setup_encoder` writes the box), and rewrites it for `cdef_order.jp2`. `opj_decompress` writes each channel to its own PGX file. Each reference equals the values computed from the sources: the BMP's red, green, blue and alpha samples for `cdef_alpha`, the same in the order alpha, blue, green, red for `cdef_order`, and the palette's columns applied to `gray_lossless.pgm` for `palette` (checked in Python, 2026-12-08).

```sh
python -B gen_jp2_boxes.py rgba rgba.bmp
python -B gen_jp2_boxes.py palette gray_lossless.j2k palette.jp2
opj_compress -i rgba.bmp -o cdef_alpha.jp2 -n 3
opj_compress -i rgba.bmp -o rgba_nomct.jp2 -n 3 -mct 0
python -B gen_jp2_boxes.py reorder rgba_nomct.jp2 cdef_order.jp2
for f in palette cdef_alpha cdef_order; do opj_decompress -i $f.jp2 -o $f.pgx; done
rm rgba.bmp rgba_nomct.jp2
```

A fixture added for a new case gets its row in the table and its command here.
