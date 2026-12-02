# Reference fixtures

`tests/reference_fixtures.rs` decodes each `.j2k` file here with `justjp2::decode` and compares every sample with the file OpenJPEG's decoder wrote for it. `tests/phase11_compat.rs` reads the same `.j2k` files' main headers.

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

Every other coding parameter is `opj_compress`'s default, as each file's COD segment and tile-parts show: one quality layer and 64×64 code-blocks unless the table says otherwise, LRCP, default precincts, no SOP or EPH, no code-block style flags, one tile-part per tile. The `_layers` fixtures exist to reach several code-blocks per sub-band and several layers, which none of the others do; their last layer is lossless. The bound for the irreversible fixtures is explained in `docs/map/territory/reference-comparison.md`.

For the reversible fixtures the reference output is sample for sample equal to the source; `reversible_references_equal_their_sources` checks it. `opj_decompress` writes the same bytes for `gray_lossless.jp2` as for `gray_lossless.j2k` (compared 2026-12-02), so the JP2 fixture shares `gray_lossless.pgm`.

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
```

`-n` is the number of resolutions (decomposition levels plus one), `-I` selects the 9/7 irreversible transform, `-r 4` asks for a 4:1 compression ratio (a list gives one ratio per layer, `1` meaning lossless), `-b` sets the code-block size, and `-t` sets the tile size. With three components `opj_compress` turns the colour transform on by default.

A fixture added for a new case gets its row in the table and its command here.
