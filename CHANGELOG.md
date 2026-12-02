# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- `decode` reads standard JPEG 2000 Part 1 codestreams: the tile body is read
  as T.800 packets (tag trees, `Lblock` lengths, the pass-count code of
  Table B.4, quality layers), code-blocks are placed by tile-component,
  resolution, sub-band and precinct coordinates, and the block coder follows
  the stripe scan and contexts of Annex D. Single-tile, single-tile-part,
  reversible (5/3, RCT), LRCP, default-precinct codestreams decode exactly,
  as J2K or JP2.
- `decode` reads irreversible codestreams: the QCD step sizes, expounded or
  derived (T.800 E-3 to E-5), are applied to each sub-band with the
  reconstruction r = 1/2 (E-6) between the block decoder and the inverse
  9/7 transform, which follows F.3 (lifting constants of Table F.4, scaling,
  periodic symmetric extension, parity from the tile-component's origin),
  and the inverse ICT follows G.3. On the 8-bit reference fixtures the
  output is within 1 of OpenJPEG's at every sample; OpenJPEG scales the
  9/7 high band by a constant slightly off 2/K, so higher bit depths can
  differ by more. QCC (per-component quantization) is still refused.
- A QCD quantization style that T.800 does not pair with the wavelet
  transform (the 9/7 with style 0, the 5/3 with style 1 or 2, a reserved
  style) is `Jp2Error::InvalidData`; the 5/3 pairings were
  `UnsupportedFeature` before.
- `dwt::dwt97_*` follow T.800 F.3 and F.4 and take the tile-component's
  origin (`dwt97_forward_1d_at`, `dwt97_inverse_1d_at`, `dwt97_forward_2d_at`,
  `dwt97_inverse_2d_at`).
- `mct::ict_forward` and `mct::ict_inverse` work on `f64` instead of `f32`.
- `quantize::StepSize::to_f64` is replaced by `StepSize::delta`, the T.800
  step of a sub-band, and `quantize::dequantize_band` now reconstructs
  real-valued coefficients from `t1::T1::decode_cblk_doubled`'s output;
  `quantize::nominal_range` and `quantize::derive_step_sizes` are added.
- `tcd::TileCoding` carries `reversible` and one `quantize::StepSize` per
  sub-band (`step_sizes`) instead of `exponents`.
- `decode` refuses what it does not read yet (several tiles or tile-parts, other progression orders, precinct sizes,
  SOP/EPH, code-block style flags, sub-sampling, image offsets, COC, QCC,
  RGN, POC and PPM/PPT markers, and a JP2 palette, component mapping or
  channel definition box) with `Jp2Error::UnsupportedFeature`.
- `decode_with_reduce` with `reduce > 0` returns `Jp2Error::UnsupportedFeature`.
- `encode` returns `Jp2Error::UnsupportedFeature` until a conforming encoder
  exists.

### Fixed

- Reversible decoding is exact; it was off by one per coefficient
  (midpoint reconstruction at the last bit-plane).
- The 5/3 inverse transform uses the periodic symmetric extension and the
  coordinate parity of T.800 Annex F, and runs rows before columns.
- Sign, magnitude-refinement and HH zero-coding contexts follow Tables D.1,
  D.3 and D.4.

### Removed

- The private tile body written by 0.1.x, and the functions that wrote it:
  `tcd::encode_tile`, `j2k::j2k_encode`, `j2k::j2k_encode_tiled`,
  `jp2::jp2_encode`. Files written by 0.1.x no longer decode.
- `t2::encode_packet` and `t2::decode_packet`, which used a non-standard
  packet header.

## [0.1.1] - 2026-03-20

### Changed

- Switch license to dual MIT OR Apache-2.0
- Set MSRV (minimum supported Rust version) to 1.80

### Added

- GitHub Actions CI (check, test, fmt, clippy across Linux/Windows/macOS)

## [0.1.0] - 2026-03-19

### Added

- **Core codec pipeline**: Full JPEG 2000 Part 1 (ITU-T T.800) encode/decode
  - MQ arithmetic coder (47-state context model)
  - Tier-1 EBCOT block coder (significance, refinement, cleanup passes)
  - Tier-2 packet assembly with all 5 progression orders (LRCP, RLCP, RPCL, PCRL, CPRL)
  - Discrete Wavelet Transform: 5/3 reversible (lossless) and 9/7 irreversible (lossy)
  - Multi-Component Transform: RCT (reversible) and ICT (irreversible)
  - Scalar quantization with DWT/MCT norm tables
- **File formats**: JP2 box format and raw J2K codestream
- **Public API**:
  - `encode()` / `decode()` with JP2/J2K auto-detection
  - `decode_with_reduce()` for reduced resolution decoding
  - `decode_region()` for region-of-interest cropping
- **Multi-tile** support with parallel tile encoding via rayon
- **Rate allocation** via `max_bytes` truncation
- **Code-block styles**: BYPASS, RESET, TERMALL mode support
- **HTJ2K foundation**: CAP marker parsing, HT flag detection (decoder stub)
- **SIMD-friendly batch operations**: RCT/ICT and DWT predict/update
- **Compatibility**: Verified header parsing of openjpeg-generated files

[0.1.1]: https://github.com/kihyun1998/justjp2/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/kihyun1998/justjp2/releases/tag/v0.1.0
