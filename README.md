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
(`tests/malformed_input.rs`). What `decode` allocates is bounded: an image
whose components hold more than
`j2k::MAX_SAMPLES` = 2^28 (268 435 456) samples in total at full resolution
is refused with `Jp2Error::UnsupportedFeature` before anything is allocated
for it, whatever `reduce` is asked for. A 2048×2048 stream made to have the
most code-blocks per sample peaks at 14.0 bytes per sample
(`cargo test --release --test allocation_bound -- --nocapture`); at that
rate a decode at the cap would take 2^28 × 14 bytes, 3.8 GB.

`decode_with_reduce` discards the finest resolution levels and returns the
lower-resolution image, equal to OpenJPEG's `opj_decompress -r` output on the
reference fixtures.

`encode` returns `Jp2Error::UnsupportedFeature` until a conforming encoder
exists: the encoder of 0.1.x wrote a tile body that no other decoder reads.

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

// Decode a specific region, in the pixel coordinates of the decoded image
justjp2::decode_region(data: &[u8], x0: u32, y0: u32, x1: u32, y1: u32) -> Result<Image>

// Encode (returns Jp2Error::UnsupportedFeature for now)
justjp2::encode(image: &Image, params: &EncodeParams) -> Result<Vec<u8>>
```

## Architecture

Built from the ground up following ITU-T T.800 (JPEG 2000 Part 1):

| Module | Description |
|--------|-------------|
| `bio` | Bit-level I/O with 0xFF bit-stuffing |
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
or the MIT License ([LICENSE-MIT](LICENSE-MIT)), at your option. See
[LICENSE.md](LICENSE.md).
