# justjp2

Pure Rust JPEG 2000 (JP2/J2K) decoder, growing toward a full Part 1 codec.

## Status

`decode` reads standard JPEG 2000 Part 1 codestreams (ITU-T T.800) when the
codestream is:

- in any number of tiles and tile-parts, with COD, QCD and QCC in the main
  header or in a tile's first tile-part header,
- reversible (the 5/3 wavelet transform, with or without the reversible
  colour transform), returned exactly, or irreversible (the 9/7 wavelet
  transform with derived or expounded scalar quantization, with or without
  the irreversible colour transform), reconstructed as T.800 defines it
  (on the 8-bit reference fixtures, within 1 of OpenJPEG's output at every
  sample),
- in any of the five progression orders, with any precinct sizes, any
  number of quality layers, SOP and EPH markers, and any code-block style
  flag of Part 1,
- with any sub-sampling of components and any image and tile offsets, each
  component returned at its own size and position on its own sample grid
  (not upsampled), with the depth and signedness the codestream declares,
- of at most 30-bit samples, with no code-block needing more than 30
  bit-planes (samples near 30 bits can need more, and are refused),

as raw J2K or wrapped in JP2. Any other codestream, and a JP2 file with a
palette, component mapping or channel definition, is refused with
`Jp2Error::UnsupportedFeature`, never decoded into a wrong image; a
codestream that breaks T.800 returns `Jp2Error::InvalidData`. The JP2
colour specification is neither applied nor reported: samples come back as
the codestream holds them, so an sYCC file returns Y, Cb and Cr.
Progression order changes (POC) and per-component coding styles (COC) are
still to come.

Sizes and counts read from the file are checked where they are read, so a
malformed or truncated file returns a `Jp2Error`: no truncated or corrupted
variant of the reference fixtures makes `decode` panic
(`tests/malformed_input.rs`).

`decode_with_reduce` discards the finest resolution levels and returns the
lower-resolution image, equal to OpenJPEG's `opj_decompress -r` output on the
reference fixtures.

`encode` returns `Jp2Error::UnsupportedFeature` until a conforming encoder
exists: the encoder of 0.1.x wrote a tile body that no other decoder reads.

## Allocation limit

A file of a few hundred bytes can declare an image of gigabytes, so what
one decode allocates is limited. `decode_with_limit` and
`decode_with_reduce_and_limit` take a limit in bytes and return
`Jp2Error::LimitExceeded`, carrying the limit and the bytes needed, before
an allocation would pass it; `decode` and `decode_with_reduce` use
`DEFAULT_LIMIT`, 2^33 bytes (8 GiB).

```rust
const LIMIT: u64 = i32::MAX as u64;

match justjp2::decode_with_limit(&bytes, LIMIT) {
    Ok(image) => println!("{}x{}", image.width, image.height),
    Err(justjp2::Jp2Error::LimitExceeded { needed, .. }) => {
        eprintln!("the image needs at least {needed} bytes")
    }
    Err(e) => eprintln!("{e}"),
}
```

The limit counts every buffer whose size the headers set, through the
image, tile, component, resolution, precinct and code-block counts and sizes
they declare: the image's sample buffers, the list of tiles, each
tile-component's sample buffers, its wavelet transform's working buffers and
its records of resolutions, sub-bands and quantization steps, each
precinct's records with the code-block records and tag trees of its
sub-bands, each tile's list of packets, and the block decoder's workspace,
kept for the whole decode and reallocated only when a code-block does not
fit it. Each is counted when it is allocated and not given back when it is
freed, as the limit of [`justbig2`](https://github.com/kihyun1998/justbig2)
is, so the counted part of what a decode holds at once never exceeds it. At
a reduced resolution the sample buffers are counted at the reduced size; the
records of the discarded resolutions are counted too, since they are built.

Not counted: the input itself; what the decoder copies or reads from it,
which grows with its length (each tile's packet data, each code-block's
coded bytes and segment lengths, the marker segments); and a tile's precinct
sizes, at most 33 pairs.

How many samples `DEFAULT_LIMIT` takes depends on the coding, in both
directions from the 2^28 samples of the cap it replaces: more at larger
code-blocks, fewer where precincts cut code-blocks small. Measured with
`cargo test --release --test allocation_bound -- --nocapture`:

- irreversible, with 4×4 code-blocks, the most per sample where no precinct
  or tile cuts a code-block smaller: 26 bytes per sample, so the default
  takes an image of 2^28 samples (7.0 × 10^9 bytes counted);
- with 64×64 code-blocks and five levels: 20.0 bytes per sample
  irreversible and 8.0 reversible, so the default takes about 4.3 × 10^8 and
  1.07 × 10^9 samples;
- irreversible, with a precinct, and so a code-block, per sample: 356 bytes
  per sample, so the default takes about 2.4 × 10^7 samples of such a stream;
- the reference fixtures count 13.4 to 75.3 bytes per sample; at its peak
  each holds at most 8 458 bytes more than it counts, and over the whole
  decode it allocates less than 16 KiB plus 16 bytes per input byte more
  (the most: 82 971 bytes from 5 867 bytes of input);
- a 4 194 304 × 1 stream with one transform level peaks 4 899 bytes above
  its count of 108 151 700 (reversible), and at 141 711 107 bytes against
  158 483 424 counted (irreversible);
- a 2048 × 2048 stream with 4×4 code-blocks and no transform levels
  allocates within 21 bytes of its count, and peaks at 58.7 MB against
  58.7 MB counted (reversible) and 92.3 MB against 109.1 MB (irreversible);
- a stream of 1 024 components, 33 resolutions and 16 tiles, decoded at
  `reduce` 32 so that no transform runs, allocates 37 338 bytes more than it
  counts from 37 248 bytes of input.

## Features

- **Decode** JP2 files and raw J2K codestreams (within the limits above)
- **Exact** reversible decoding (5/3 DWT + RCT), checked sample for sample against OpenJPEG
- **Irreversible** decoding (dequantization, 9/7 DWT + ICT) as T.800 defines it, within 1 of OpenJPEG on the 8-bit reference fixtures
- **Region of interest** decoding (crop to a specific area)
- **Format auto-detection** (JP2 vs J2K)
- No unsafe code, no C dependencies

## Quick Start

```rust
let bytes = std::fs::read("image.j2k").unwrap();
let decoded = justjp2::decode(&bytes).unwrap();
println!("{}x{}, {} components", decoded.width, decoded.height, decoded.components.len());
```

## Supported Formats

| Format | Extension | Encode | Decode |
|--------|-----------|--------|--------|
| JP2    | `.jp2`    | No     | Yes    |
| J2K    | `.j2k`    | No     | Yes    |

## API

```rust
// Decode (auto-detects JP2 vs J2K)
justjp2::decode(data: &[u8]) -> Result<Image>

// Decode at reduced resolution: each side divided by 2^reduce, rounding up
justjp2::decode_with_reduce(data: &[u8], reduce: u32) -> Result<Image>

// Decode with a limit in bytes on what the decode allocates; `decode` and
// `decode_with_reduce` use DEFAULT_LIMIT
justjp2::decode_with_limit(data: &[u8], limit: u64) -> Result<Image>
justjp2::decode_with_reduce_and_limit(data: &[u8], reduce: u32, limit: u64) -> Result<Image>

// Decode a specific region, in the pixel coordinates of the decoded image
justjp2::decode_region(data: &[u8], x0: u32, y0: u32, x1: u32, y1: u32) -> Result<Image>

// Encode (returns Jp2Error::UnsupportedFeature for now)
justjp2::encode(image: &Image, params: &EncodeParams) -> Result<Vec<u8>>
```

## Architecture

Follows ITU-T T.800 (JPEG 2000 Part 1). These parts follow the source of
[OpenJPEG](https://github.com/uclouvain/openjpeg) instead:

- `mqc`: reading raw bits in the decoder; raw coding, the segmentation symbol
  and the restart in the encoder. The handling of empty data in the decoder's
  initialisation matches OpenJPEG's
- `t2`: reading the number of coding passes
- `t1`: in part, the loop over the coding passes among it
- `quantize`: the norm tables, the norm lookups and the step size calculation

OpenJPEG's copyright notice and licence (BSD 2-Clause) are in
[LICENSE-OPENJPEG](https://github.com/kihyun1998/justjp2/blob/v0.2.1/LICENSE-OPENJPEG).

| Module | Description |
|--------|-------------|
| `bio` | Bit-level I/O with 0xFF bit-stuffing |
| `budget` | The bytes one decode may allocate |
| `tgt` | Tag tree encoder/decoder |
| `mqc` | MQ arithmetic coder (47-state context model) |
| `t1` | Tier-1 EBCOT block coder (sig/ref/cleanup passes) |
| `dwt` | Discrete Wavelet Transform (5/3 reversible, 9/7 irreversible) |
| `mct` | Multi-Component Transform (RCT/ICT color transforms) |
| `quantize` | Scalar quantization with DWT/MCT norm tables |
| `t2` | Tier-2 packet header and body decoding |
| `pi` | Packet iterator (LRCP, RLCP, RPCL, PCRL, CPRL) |
| `tcd` | Tile decoder: packets, code-blocks, inverse transforms |
| `marker` | J2K marker segment parsing |
| `j2k` | J2K codestream decoding |
| `jp2_box` | JP2 box format parser |
| `jp2` | JP2 file format decoding |

## License

Licensed under either of the Apache License, Version 2.0 ([LICENSE](LICENSE))
or the MIT License ([LICENSE-MIT](LICENSE-MIT)), at your option. The parts
that follow OpenJPEG, named under [Architecture](#architecture), are also
under OpenJPEG's BSD 2-Clause licence ([LICENSE-OPENJPEG](https://github.com/kihyun1998/justjp2/blob/v0.2.1/LICENSE-OPENJPEG)).
See [LICENSE.md](https://github.com/kihyun1998/justjp2/blob/v0.2.1/LICENSE.md).
