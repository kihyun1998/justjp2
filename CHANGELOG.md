# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.0] - 2026-12-24

### Added

- `decode` reads COC (T.800 A.6.2), in the main header and in a tile's first
  tile-part header, so each component may have its own decomposition levels,
  code-block size and style, precinct sizes and wavelet transform. Each
  component's coding follows A.6.2's precedence (tile-part COC, tile-part
  COD, main COC, main COD), and every COC is checked as COD is.
- `decode` reads RGN (A.6.3) and scales a Maxshift region of interest back
  as Annex H.1 says. Only the Maxshift style of Part 1 is read; any other
  is `Jp2Error::UnsupportedFeature`.
- `decode` reads POC (A.6.6) in the main header and in tile-part headers,
  and reads each tile's packets in its progression order volumes (B.12.2),
  each volume skipping the packets earlier ones gave. A tile's POC, which
  may be spread over its tile-part headers, replaces the main header's, and
  a POC replaces COD's progression order. Each POC change is checked
  against Table A.32 where it is read, used or not, and a CEpoc of 0 is
  256 whether it takes one byte or two. A POC tile whose body ends between
  two packets decodes from the packets it has, the rest being empty, as
  B.12.3 lets its last volume be incomplete; a tile without POC whose body
  ends early is still an error.
- `decode` reads packet headers packed in PPM marker segments in the main
  header (A.7.4) or in PPT marker segments in tile-part headers (A.7.5),
  each series joined in the order of its index; the bodies come from the
  tile data. PPM gives each tile-part, in codestream order, its own entry;
  PPT applies to its own tile only. A codestream with both, a repeated
  index in one header, a PPM segment that ends inside an Nppm, PPM bytes
  after the last entry that make no entry, a PPT after tile-parts whose
  data held their own headers, and packed headers that end between two
  packets before a tile's last are `Jp2Error::InvalidData`; packed headers
  that end inside a packet are `Jp2Error::OutOfBounds`, as a body is. In a
  tile with a POC, packed headers that end between two packets end the
  tile's packets, as a body does.
- `decode` applies a JP2 file's palette and component mapping (T.800
  I.5.3.4, I.5.3.5): each channel the mapping names is a codestream
  component used directly or mapped through a palette column, with the
  column's depth and signedness. A palette index outside the palette takes
  its first or last entry.
- `decode` applies a JP2 file's channel definition (I.5.3.6): each colour
  channel moves to the index of its colour, less one, and each channel's
  type is returned.
- `Image::color` returns a JP2 file's first colour specification, as
  `ColorSpec::Enumerated` with its `EnumCS` value or `ColorSpec::Icc` with
  the profile's bytes; it is `None` for a codestream. No colour conversion
  is made.
- `Component::channel_type` returns what a channel's samples mean, a
  `ChannelType`: as a JP2 channel definition says, `Color` for every
  channel of a JP2 file without one, and `Unspecified` for every component
  of a codestream.
- `jp2::jp2_read` returns a `jp2::Jp2File`, the codestream with the JP2
  header's colour specification, palette, component mapping and channel
  definition in private fields, `Jp2File::codestream` gives the codestream,
  and `Jp2File::apply` takes the file and applies the header to a decoded
  image, moving the colour specification into it, an ICC profile uncopied;
  `jp2::jp2_decode_with_budget` decodes a JP2 file under a `Budget`, which
  is charged for each channel the palette and mapping make.

### Changed

- **Breaking:** `Image` has a `color` field and `Component` a
  `channel_type` field. A caller that builds either with a struct literal
  adds them (`color: None`, `channel_type: ChannelType::Unspecified` for a
  codestream's values); one that only reads them, as `justpdf` does,
  changes nothing.
- **Breaking:** `jp2::jp2_codestream` is removed; `jp2::jp2_read(data)?
  .codestream()` gives the same bytes.
- **Breaking:** `jp2_box::read_colr` takes a colour specification box's
  content and returns `Option<ColorSpec>`, `None` for a method other than
  1 or 2, which it refused before; `jp2_box::write_colr` takes a
  `ColorSpec`; `jp2_box::ColrBox` is removed. `read_colr` is the parser
  `decode` uses.
- **Breaking:** `types::ColorSpace` is removed; nothing used it, and
  `ColorSpec` is the colour type.
- **Breaking:** encoder-side functions that nothing in the crate called are
  removed: `quantize::dwt_getnorm`, `quantize::dwt_getnorm_real`,
  `quantize::mct_getnorm`, `quantize::mct_getnorm_real` and
  `quantize::calc_stepsizes`; and `mqc::MqcEncoder`'s `bypass_init`,
  `bypass_enc`, `bypass_flush`, `segmark` and `restart_init`. What `decode`
  returns is unchanged.
- **Breaking:** `set_cur_ctx` of `mqc::MqcEncoder` and `mqc::MqcDecoder` is
  removed. Nothing in the crate called it, and `encode` and `decode` take the
  context.
- `t1::T1::encode_cblk` gives a pass that does not end a codeword segment
  the bytes finished by its end as `CblkPass::rate`, where it gave every
  such pass the length of the whole code-block. Decoding only that many
  bytes may not give all of the pass. The coded bytes are the same.
- A JP2 file with a palette, component mapping or channel definition is
  decoded instead of refused with `Jp2Error::UnsupportedFeature`. One whose
  palette, mapping or channel definition breaks Annex I is
  `Jp2Error::InvalidData`: a palette without a mapping or the reverse, one
  of them twice, a box too short for its fields, a reserved value, a
  mapping to a component or column that is not there, and a channel
  definition that names a channel or colour past the channels, leaves a
  channel out, or gives two channels one type and association other than
  65 535. A palette column deeper than 30 bits, and a channel described
  with two types, are `Jp2Error::UnsupportedFeature`.
- The first colour specification box is the one returned, and one whose
  method is neither 1 nor 2 is ignored, as I.5.3.3 says; before, a later
  box replaced an earlier one and such a method was refused.
- Each JP2 header box is read from its own bytes, so a colour
  specification longer than its fields no longer has its last bytes read as
  the next box.

- `j2k_read_header` returns `Jp2Error::InvalidData` for a PPM it cannot
  read or a second PPM of one Zppm, as it does for a POC, where it skipped
  PPM before.

- The colour transform over components whose COC gives them different
  wavelet transforms is `Jp2Error::InvalidData`, and so is a `reduce` above
  any one component's decomposition levels.
- `tcd::TileCoding` keeps the tile's layers, progression order volumes
  (`progressions`, in place of `prog_order`), whether they come from a POC
  (`from_poc`), SOP, EPH and colour
  transform, and a `tcd::ComponentCoding` per component with its
  levels, code-block size and style, precinct exponents, transform,
  quantization and ROI shift.
- `tcd::decode_tile` takes a `tcd::TilePackets`, the tile's body and its
  packed packet headers if any, in place of the body;
  `t2::read_packed_packet` and `marker::read_packed_headers` are added.
- **Breaking:** `pi::packet_order` is replaced by `pi::PacketOrder`.
  `PacketOrder::new` takes the tile's progression order volumes
  (`pi::Progression`) in place of one order and counts their packets,
  `PacketOrder::count` gives the count, and `PacketOrder::list` takes the
  tile's origin and lists the packets.
- `j2k::J2kHeader` keeps the main header's POC (`poc`), and
  `marker::read_poc`, `marker::PocMarker` and `marker::PocChange` are added.
- `j2k::J2kHeader` keeps the main header's COC and RGN markers (`coc`,
  `rgn`), unchecked as its COD is, so `j2k::j2k_read_header` returns a COC or
  RGN that `decode` refuses; `marker::read_coc`, `marker::read_rgn`,
  `marker::CocMarker`, `marker::RgnMarker` and `marker::ComponentStyle`
  are added.
- **Breaking:** `marker::CodMarker` keeps SPcod in a
  `marker::ComponentStyle` (`style`), the type `marker::CocMarker` keeps
  SPcoc in beside Scoc: `num_decomp`, `cblk_width_exp`, `cblk_height_exp`,
  `cblk_style`, `transform` and `precinct_sizes` are read and written
  through `style`.
- A packet header may give a code-block up to 292 zero bit-planes, the
  largest Mb of 37 plus the largest ROI shift of 255, instead of 37; the
  sub-band's own Mb + s is checked after.
- `t1::T1::decode_cblk` and `decode_cblk_doubled` take the bit-plane count
  with the ROI shift included (Mb + s − P) and use `roishift` only to scale
  the region back; a count above 30 is refused.
- **Breaking:** `t2::read_packet` and `t2::read_packed_packet` take a
  `&mut budget::Budget` after the packet syntax, and charge to it the
  storage of the codeword segment lengths they add to each code-block.
  `t2::CodeBlock` has a private field, so it is made with `Default` instead
  of a struct literal.
- Each code-block's codeword segment lengths count against the limit. A
  packet header gives one per segment, one per pass under termination on
  each pass, and an empty segment takes only its length field: a header of
  empty segments held about 38 bytes and allocated about 254 per input byte
  outside the limit, and a TERMALL stream with 8×8 code-blocks held up to
  29 057 bytes more than it counted. The count of a decode grows by at
  least one `usize` slot, 8 bytes on a 64-bit target, for each code-block
  with data.
- What a decode builds or copies from the input counts against the limit:
  each marker segment it keeps (SIZ's components, the precinct sizes of COD
  and COC, the step sizes of QCD and QCC, the changes of POC) and the lists
  of COC, QCC, RGN, PPM and PPT segments of each header; each tile's packet
  data, packed packet headers and POC changes joined over its tile-parts,
  and each code-block's coded bytes, at their whole new capacity each time
  they grow; and a JP2 file's palette, component mapping and channel
  definitions, with the lists that apply the channel definition. These were
  left to the input's length, but held many bytes per input byte outside
  the limit: up to 8.7 for a QCC kept, 8.0 for a channel definition, 4.0
  for a palette, and 4.08 for coded bytes of one byte per code-block; and a
  decode's peak passed its count in proportion to its input (162 962 bytes
  for a 32 186-byte stream). Left uncounted are three copies of the input
  made once at their exact size: the joined PPM segments, a JP2 file's ICC
  profile, and the block decoder's copy of each codeword segment it
  decodes. A copy that grows counts the sum of the capacities it passes
  through, less than four times its length: 65 536 coded bytes given to a
  code-block in one layer add two bytes per byte to a decode's count, its
  tile's body and its block's, and four when one more byte comes in a
  second layer. `Jp2Error::LimitExceeded` for an image now includes the
  header's bytes counted before it.
- A decode counts less against the limit: each resolution's precinct counts
  are held and counted once rather than twice, and the next layer of each
  resolution is no longer counted three times; and a channel that uses a
  component directly takes the component's samples where no later channel
  uses it, rather than a copy. The reference fixtures count 124 to
  8 784 bytes less, and a stream of 1 024 components, 33 resolutions and
  16 tiles 144 MB where it counted 177 MB; a palette and component mapping
  count one `usize` more for each codestream component.
- Putting a tile's packets in order takes time in proportion to the input
  and the bytes counted against the limit, where it took volumes × layers ×
  resolutions × components, whether a volume gave packets or not, and the
  main header's POC was gone through again for every tile. A 926-byte stream
  of 16 empty components, 65 535 layers and 100 volumes took 2.4 s and takes
  under 1 ms. The packets and their order are the same. What orders them
  counts against the limit: the reference fixtures count 32 to 1 796 bytes
  more for it.
- Reading a packet takes time in proportion to the bits of its header and the
  code-blocks it adds to, where every packet went through every code-block of
  its precinct and, unless it was empty, through the inclusion tag tree for
  each. An 8 081-byte stream of 65 536 code-blocks and 8 000 layers whose
  packets include no code-block took 24 to 62 s and takes under 20 ms. A
  packet that first includes very many code-blocks takes longer to read: one
  that includes all of 65 536 takes 1.2 to 1.5 times as long. What a packet
  holds is read the same. Each code-block counts 8 bytes more against the
  limit, and the list of the code-blocks a header first reaches is counted
  too: the reference fixtures count 56 to 4 144 bytes more.
- Checking the progression orders of POC and COD against the components'
  sub-sampling takes time in proportion to the input, where every component
  was gone through again for each change of a POC and each tile's COD. A
  2.1 MB stream of 16 384 components with 7 281 changes in each of 32
  tile-parts took 3.5 to 3.8 s and takes 15 ms. What is decoded and what is
  refused are the same.
- A JP2 file's component mapping is checked against its palette once, where
  it was checked again for each JP2 header box. A 1 MB file of a mapping of
  125 000 channels and 62 500 empty header boxes took 2.9 s and takes 7 ms.
  What is refused and the errors are the same.
- Applying a JP2 file's channel definition takes time in proportion to its
  channels, where it took the square of them. A 656 KB file of 65 534
  channels in reverse order took 0.93 to 1.09 s and takes 7.5 to 8.7 ms. The
  channels, their order and types, and the errors are the same. The lists
  that apply it count 29 bytes a channel against the limit on a 64-bit
  target.
- A second QCC, COC or RGN for one component, or a second PPM or PPT of
  one index, in one header is `Jp2Error::InvalidData` once that header is
  read rather than where it is met, naming the lowest such index; two
  channels a JP2 channel definition gives one type and association are
  found after its other checks, naming the two lowest such channels.
- The code that followed OpenJPEG's source, listed under 0.2.1, is gone: the
  encoder-side functions named above are removed, and the rest is written
  again from T.800. Some choices T.800 leaves open are still the same as
  OpenJPEG's: coefficients held doubled at the midpoint while a code-block is
  decoded, the place of a channel that a colour channel displaces, the nearest
  entry for a palette index outside the palette, and samples rounded half to
  even. The list may not be complete.

### Fixed

- `bio::BioWriter::flush` writes the byte that must follow a last `0xFF`
  (T.800 B.10.1), one byte more than before in that case. Without it
  `bio::BioReader::inalign` failed at the end of those bytes. `decode` does
  not use the writer.

### Removed

- `LICENSE-OPENJPEG`, OpenJPEG's notice, which 0.2.1 carries for that code.
  The manifest's licence is `MIT OR Apache-2.0`.

## [0.2.1] - 2026-12-22

The code is that of 0.2.0.

### Added

- `LICENSE-OPENJPEG`, the licence file of
  [OpenJPEG](https://github.com/uclouvain/openjpeg) (BSD 2-Clause), whole,
  and after it the copyright notices that only the headers of its source files
  carry.
  Parts of this crate follow OpenJPEG's source, and 0.2.0 did not carry its
  notice:
  - `mqc`: reading raw bits in the decoder; raw coding, the segmentation symbol
    and the restart in the encoder. The handling of empty data in the decoder's
    initialisation matches OpenJPEG's
  - `t2`: reading the number of coding passes
  - `t1`: in part, the loop over the coding passes among it
  - `quantize`: the norm tables, the norm lookups and the step size calculation

### Changed

- The manifest's licence is `(MIT OR Apache-2.0) AND BSD-2-Clause`; it was
  `MIT OR Apache-2.0`.
- The README names the parts that follow OpenJPEG, and no longer says that the
  whole crate is built from the ground up from T.800.

## [0.2.0] - 2026-12-07

### Added

- An allocation limit for one decode. `decode_with_limit` and
  `decode_with_reduce_and_limit` take a limit in bytes and return
  `Jp2Error::LimitExceeded { limit, needed }` before an allocation would
  pass it. The limit counts every buffer whose size the headers set (the
  image's and each tile-component's sample buffers, the wavelet transform's
  working buffers, the list of tiles, the records of components,
  resolutions, sub-bands, quantization steps, precincts and code-blocks, the
  tag trees, each tile's list of packets and the block decoder's workspace),
  each when it is allocated and not given back when it is freed; it does not
  count the input and what grows with the input's length. `decode` and
  `decode_with_reduce` use `DEFAULT_LIMIT`, 2^33 bytes, which takes an image
  of 2^28 samples irreversibly coded with 4×4 code-blocks, more at larger
  code-blocks and fewer where precincts cut code-blocks smaller.
- `budget::Budget`, which counts the bytes of one decode, and
  `j2k::j2k_decode_with_budget`, which decodes against one.

### Changed

- `Jp2Error` is `#[non_exhaustive]`: a `match` on it outside this crate
  needs a wildcard arm.

- `decode` reads standard JPEG 2000 Part 1 codestreams: the tile body is read
  as T.800 packets (tag trees, `Lblock` lengths, the pass-count code of
  Table B.4, quality layers), code-blocks are placed by tile-component,
  resolution, sub-band and precinct coordinates, and the block coder follows
  the stripe scan and contexts of Annex D. Reversible (5/3, RCT)
  codestreams decode exactly, as J2K or JP2.
- `decode` reads several tiles and several tile-parts per tile, COD and QCD
  in a tile's first tile-part header, all five progression orders (B.12.1),
  precinct sizes, SOP and EPH markers, and every code-block style flag of
  Part 1: selective arithmetic coding bypass, context reset, termination on
  each pass with one length per codeword segment (B.10.7.2), vertically
  causal contexts, predictable termination and segmentation symbols.
- `decode_with_reduce` returns the image at a reduced resolution, for J2K
  and JP2, equal to OpenJPEG's on the reference fixtures; a `reduce` above a
  tile's decomposition levels is `Jp2Error::InvalidData`.
- `pi::PiIterator`, `PiImage` and `PiParams` are replaced by
  `pi::packet_order`, which takes each resolution's position and precinct
  exponents, as the position-led orders need.
- `t2::read_packet` takes a `t2::PacketSyntax` (SOP, EPH, code-block style),
  and `t2::CodeBlock` records its codeword segments.
- `t1::T1::decode_cblk` and `decode_cblk_doubled` take the length of each
  codeword segment instead of per-pass byte offsets; `t1::CblkStyle` gains
  `terminates_after` and `is_raw`.
- `tcd::decode_tile` takes the tile's rectangle and a `reduce`;
  `tcd::TileCoding` carries the progression order, the precinct exponents and
  a `t2::PacketSyntax`; `tcd::TileComponent` carries the sub-sampling
  factors.
- `marker::CodMarker` keeps the precinct sizes (`precinct_sizes`).
- `jp2::jp2_codestream` returns the codestream of a JP2 file, and
  `jp2::jp2_decode_with_reduce` decodes a JP2 file at a reduced resolution;
  `jp2::jp2_decode` and `decode_with_reduce` both go through it.
- `decode` reads irreversible codestreams: the QCD step sizes, expounded or
  derived (T.800 E-3 to E-5), are applied to each sub-band with the
  reconstruction r = 1/2 (E-6) between the block decoder and the inverse
  9/7 transform, which follows F.3 (lifting constants of Table F.4, scaling,
  periodic symmetric extension, parity from the tile-component's origin),
  and the inverse ICT follows G.3. On the 8-bit reference fixtures the
  output is within 1 of OpenJPEG's at every sample; OpenJPEG scales the
  9/7 high band by a constant slightly off 2/K, so higher bit depths can
  differ by more.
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
- `tcd::TileCoding` carries `reversible` and, for each component, a
  `tcd::Quantization` with its guard bits and one `quantize::StepSize` per
  sub-band, instead of `exponents`.
- `decode` refuses what it does not read yet (COC, RGN, POC and PPM/PPT
  markers, code-block style bits outside T.800, and a JP2 palette, component
  mapping or channel definition box) with `Jp2Error::UnsupportedFeature`.
- `decode` reads components sub-sampled by any `XRsiz` and `YRsiz`, and any
  image and tile offsets (T.800 B.2 to B.3). Each component of `Image` is
  returned at its own size on its own sample grid, not upsampled, with the
  precision and signedness the codestream declares for it.
- `decode` reads QCC, in the main header and in a tile's first tile-part
  header, with T.800 A.6.5's precedence (tile-part QCC, tile-part QCD, main
  QCC, main QCD), so components of differing depth decode. This reverses the
  earlier refusal of QCC, which had been kept for want of a fixture to check
  it against; `depths.j2k` is that fixture. `marker::read_qcc` is added and
  `j2k::J2kHeader` carries the main header's QCC markers by component index
  (`qcc`, a `BTreeMap<u16, QcdMarker>`).
- `Image` and `Component` gain `x0` and `y0`: the image area's corner on the
  reference grid and each component's first sample on its own grid
  (T.800 B-1), divided by `2^reduce` with rounding up at a reduced
  resolution. `Image.width` and `height` are the image area's size, not
  component 0's; the two differ only when component 0 is sub-sampled. A
  caller that builds an `Image` or `Component` with a struct literal must set
  `x0` and `y0` (0 for a codestream without offsets), and a caller that
  interleaves components must handle a sub-sampled component at its own
  size, as `width` × `height` samples.
- `decode_region` takes its rectangle in the pixel coordinates of the
  decoded image, (0, 0) being the image area's corner, where it took
  reference grid coordinates before: a caller that passed reference grid
  coordinates for an image with an offset must now subtract (XOsiz, YOsiz).
  Each component keeps the samples whose reference grid points fall inside
  the rectangle, both edges rounded up as B-1 does, where the near edge was
  rounded down before; for a component that is not sub-sampled the two
  roundings agree, and only such components without offsets were decoded
  before.
- `j2k::j2k_decode`, `j2k::j2k_decode_with_reduce`, `jp2::jp2_decode` and
  `jp2::jp2_decode_with_reduce` return an `Image`; `tcd::TcdComponent` is
  removed.
- `tcd::decode_tile` and `pi::packet_order` take a `&mut budget::Budget`,
  `t2::PrecinctBand::new` takes one and returns a `Result`, and
  `pi::packet_order` returns a `Result`; `tgt::TgtTree::heap_bytes` gives
  the bytes a tag tree allocates.
- `tcd::decode_tile` also takes the block decoder's workspace, a
  `&mut t1::T1` kept for the whole decode; `t1::T1::reset_for` makes it the
  next code-block, reallocating and charging a `Budget` only when the
  code-block does not fit, and `t1::to_signed` converts one decoded
  coefficient.
- `dwt::dwt53_inverse_2d_at` and `dwt::dwt97_inverse_2d_at` take a
  `&mut dwt::InverseScratch`, the transform's working buffers, which
  `InverseScratch::charged` charges to a `Budget` and `InverseScratch::new`
  allocates uncounted; `dwt::InverseSample` names the sample types it
  holds.
- `Jp2Error::InvalidData` answers what T.800 does not allow and was used
  unchecked before: a first tile that ends before the image offset (B-4),
  more than 16 384 components, the colour transform over first three
  components of differing sub-sampling or precision (G.2, G.3), a QCC for a
  component the image does not have or a second QCC for one component in a
  header, and a JP2 box length shorter than its header or longer than what
  holds it.
- The tile decoder compares a tile's packet count with its body length
  before it allocates the precincts, so a short stream declaring one
  precinct per sample is refused without allocating them.
- `encode` returns `Jp2Error::UnsupportedFeature` until a conforming encoder
  exists.

### Fixed

- Reversible decoding is exact; it was off by one per coefficient
  (midpoint reconstruction at the last bit-plane).
- The 5/3 inverse transform uses the periodic symmetric extension and the
  coordinate parity of T.800 Annex F, and runs rows before columns.
- Sign, magnitude-refinement and HH zero-coding contexts follow Tables D.1,
  D.3 and D.4.
- A terminated codeword segment keeps the contexts, in the block decoder
  and encoder (T.800 D.4); both reset them at each termination before.

### Removed

- The private tile body written by 0.1.x, and the functions that wrote it:
  `tcd::encode_tile`, `j2k::j2k_encode`, `j2k::j2k_encode_tiled`,
  `jp2::jp2_encode`. Files written by 0.1.x no longer decode.
- `t2::encode_packet` and `t2::decode_packet`, which used a non-standard
  packet header.
- The `rayon` dependency, unused since the parallel tile encoder was removed.
- `tests/` from the published package: the tests read fixtures that were
  never packaged, so they could not run from it.

## 0.1.1 - 2026-03-20

### Changed

- Switch license to dual MIT OR Apache-2.0
- Set MSRV (minimum supported Rust version) to 1.80

### Added

- GitHub Actions CI (check, test, fmt, clippy across Linux/Windows/macOS)

## 0.1.0 - 2026-03-19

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

[Unreleased]: https://github.com/kihyun1998/justjp2/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/kihyun1998/justjp2/compare/v0.2.0...v0.3.0
[0.2.1]: https://github.com/kihyun1998/justjp2/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/kihyun1998/justjp2/tree/v0.2.0
