# jp2-container

## What it is
The JP2 file format: the box structure that wraps a J2K codestream (signature, file type, JP2 header, contiguous codestream), and what the JP2 header does to the decoded image: the palette and component mapping that make its channels, the channel definition that orders and types them, and the colour specification it returns.

## Governing decisions
- `docs/agents/thegraph.md` names ITU-T T.800 as binding and OpenJPEG as an example (maintainer, 2026-12-02); its Annex I is the box format, as the module doc of `jp2_box.rs` says.
- Palettes, component mappings and channel definitions are applied as OpenJPEG's library applies them (`jp2.c — opj_jp2_apply_pclr`, `opj_jp2_apply_cdef`), reversing the refusal decided at #3's review (maintainer, 2026-12-08, at the confirm stop of #8).
- Where OpenJPEG departs from T.800, T.800 is followed and the departure is listed below: `docs/agents/thegraph.md`'s table names T.800 binding and OpenJPEG an example.
- The colour specification is returned, not applied: no sYCC or ICC conversion, since OpenJPEG converts sYCC only in `opj_decompress`, not in its library (maintainer, 2026-12-08).

## Design model
Read from the source and run, 2026-12-08, with #14.
- There is no JP2 writer. The box writers in `jp2_box.rs` remain, used by tests. `jp2_box::read_colr` is the one colour specification parser, used by `jp2_read`; before check-it's question on #14 a second parser in `jp2.rs` did the decoding and `read_colr` refused method 3.
- Reading: `jp2::jp2_read` requires JP then FTYP first, walks the remaining boxes, reads each JP2 header sub-box from its own bytes, takes the first JP2C and stops, returning a `Jp2File`: the codestream and the header's colour specification, palette, component mapping and channel definition, in private fields, so `Jp2File::apply` takes only a header `jp2_read` has checked (maintainer, 2026-12-08). Before #14 the sub-boxes were read from the file's reader, so a `colr` of method 1 longer than 7 bytes left its last bytes to be read as the next box header. `jp2_decode_with_budget` decodes the codestream with `j2k::j2k_decode_with_budget` and hands the image to `Jp2File::apply`; `jp2_decode`, `jp2_decode_with_reduce` and `lib::decode_with_reduce_and_limit` all go through it, so JP2 decoding has one path.
- Colour specification (I.5.3.3): the first `colr` of method 1 or 2 is `Image::color`, `ColorSpec::Enumerated(EnumCS)` or `ColorSpec::Icc(profile)`; a later one is not read, and one of any other method is skipped, as I.5.3.3 says to ignore it, and does not count as the first. A `colr` shorter than its three fields, or of method 1 without four bytes of EnumCS, is `InvalidData`. Bytes past EnumCS are ignored. None for a codestream or a JP2 file with no such box.
- Palette and mapping (I.5.3.4, I.5.3.5): `pclr` gives NE (1 to 1024) entries of NPC (at least 1) columns, each column's depth the low 7 bits of Bi plus one, each value in the low bits of `ceil(depth / 8)` bytes; a column deeper than `j2k::MAX_PRECISION` (30) is `UnsupportedFeature`, which takes in the reserved depths above 38. `cmap` gives one channel per 4 bytes, its length a whole number of channels: MTYP 0 uses component CMP directly (PCOL must be 0), MTYP 1 maps it through column PCOL; any other MTYP is reserved and `InvalidData`. A `pclr` without a `cmap`, a `cmap` without a `pclr`, two of either, or a PCOL past the columns is `InvalidData` once the header is read, before the codestream is decoded; a CMP past the decoded components is `InvalidData` in `apply`. Each channel keeps its component's position, size and sub-sampling, and takes the column's depth and signedness or its component's.
- Channel definition (I.5.3.6): every channel needs at least one description, and a channel or colour (Asoc − 1, for Asoc other than 0 and 65 535) past the channels is `InvalidData`, as OpenJPEG's `opj_jp2_check_color` has it. Two channels with one Typ and Asoc are `InvalidData`, a Typ or Asoc of 65 535 aside (I.5.3.6: "There shall not be more than one channel in a JP2 file with a the same Typi and Asoci value pair, with the exception of Typi and Asoci values of 2^16 − 1"); one channel described twice with the same Typ and Asoc is one channel. One channel described with two Typ values is `UnsupportedFeature`: I.5.3.6 lets a box give one channel several descriptions, but a `Component` holds one type (maintainer, 2026-12-08). Typ 3 to 65 534 is reserved and `InvalidData`. The channels are then ordered by OpenJPEG's swaps: for each description in order, a colour channel whose colour is not its index swaps places with the channel at that index, and the later descriptions follow the swap. Each channel carries its type (`Component::channel_type`) when it moves.
- Without a channel definition every channel of a JP2 file is `ChannelType::Color`, since I.5.3.6 forbids the box only where every channel is a colour channel in colour order; every component of a codestream is `ChannelType::Unspecified`.
- Box headers support the 16-byte extended length and length 0 (to end of file) on read; `write_box_header` truncates the total to 32 bits.
- Input bound: a box length below its header, or reaching past what holds it (the file for a top-level box, the JP2 header box for a sub-box), is `InvalidData` (`jp2::box_content_len`, #6); a length of 0 runs the box to the end of what holds it (T.800 I.4). A palette's values take at most four bytes each from at least one input byte each, so they are bounded by the input and not charged; the channels `apply` makes are charged to the decode's budget, one `Component` and the samples of each, and held at the size charged (`tests/allocation_bound.rs — the_channels_a_palette_makes_are_counted`, `the_channels_a_mapping_makes_are_held_at_the_size_counted`).

Where T.800 is silent, OpenJPEG is followed:
- A palette index below 0 takes entry 0, and one past the palette its last entry (`opj_jp2_apply_pclr`).
- The order the channel definition gives the channels is OpenJPEG's: T.800 sets which channel holds which colour, not an order to return them in. With two non-colour channels before the colours, the swaps return them in reverse order.

Where OpenJPEG 2.5.4 departs from T.800 (read from `jp2.c`, 2026-12-08):
- It takes the component mapping's channel count from the palette's column count and requires each palette channel's PCOL to equal its index (`opj_jp2_check_color`, "Implementation limitation"), so it cannot read a mapping that uses a component directly beside the palette's columns, which I.5.3.5 allows. Here the count is the box length over 4.
- It refuses a `cmap` read before the `pclr` ("Need to read a PCLR box before the CMAP box"); I.5.3 lets each come anywhere after the image header. Here the order does not matter.
- It ignores a `pclr` without a `cmap`, decoding the indices; I.5.3.4 requires both. Here it is `InvalidData`.
- It stores a signed palette column's values without sign extension, so an 8-bit signed entry of 0xFF is 255; here it is −1. It does not clear the padding bits above a column's depth; here they are dropped.
- It marks a channel's type on the index the description names after the swap, so an opacity channel that a later colour swaps out of its place loses its mark: `memcpy` moves each channel's type with it, then `comps[cn].alpha = typ` writes the colour's type, 0, on the channel swapped into the colour's old place (`opj_jp2_apply_cdef`). Here a type stays with its channel.
- It accepts reserved Typ values and two channels of one Typ and Asoc, two colour channels of one colour among them.
- Where one channel is described with two Typ values, it keeps the last description's on that place; here it is `UnsupportedFeature` (above).
- Where an image has one component and its component mapping uses no palette column, it rewrites every mapping to the palette column of its index and applies the palette (`opj_jp2_check_color`, "Issue 235/447 weird cmap"); here MTYP 0 uses the component directly, as I.5.3.5 says, so every channel is the index component (check-it's lens and proving agent, a probe against `opj_decompress`, 2026-12-08).
- It reads a JP2 header sub-box (`ihdr`, `colr`, `bpcc`, `pclr`, `cmap` or `cdef`) found at the top level, outside the JP2 header box (`opj_jp2_read_header_procedure`, "Found a misplaced ... box outside jp2h box"); I.5.3 puts them inside the JP2 header box, and here one outside it is skipped.
- It gives a channel that uses a component directly the depth and signedness of the palette column of the channel's index (`opj_jp2_apply_pclr`); here such a channel keeps its component's, as I.5.3.5 maps no column to it.
- It refuses a second `colr` shorter than its three fields ("Bad COLR header box (bad size)"), checking the size before it skips a box after the first; here a box after the first is not read, as I.5.3.3 says.

## Code
- `src/jp2.rs — jp2_decode`, `jp2_decode_with_reduce`, `jp2_decode_with_budget`, `jp2_read`, `Jp2File`, `Jp2File::codestream`, `Jp2File::apply`, `Palette`, `PaletteColumn`, `ChannelMapping`, `ChannelDescription`, `read_jp2h`, `read_palette`, `read_mapping`, `read_channels`, `map_channels`, `define_channels`, `box_content_len`
- `src/lib.rs — Image::color`, `ColorSpec`, `Component::channel_type`, `ChannelType`
- `src/jp2_box.rs — read_box_header`, `write_box_header`, `write_box_header_xl`, `IhdrBox`, `read_ihdr`, `write_ihdr`, `read_colr`, `write_colr`, the `JP2_*` and `CS_*` constants
- Tests: `tests/phase10_jp2.rs` (a test per rule above, on JP2 files built around `gray_lossless.j2k`, and `box_lengths_shorter_than_the_header_or_past_the_container_are_invalid`), `tests/reference_fixtures.rs` (`a_palette_maps_its_index_component_into_its_columns`, `a_channel_definition_marks_the_opacity_channel`, `a_channel_definition_orders_the_colour_channels`, `each_jp2_fixture_returns_its_colour_space_and_channel_types`)

## Reference behaviour
- `tests/fixtures/gray_lossless.jp2`, written by OpenJPEG 2.5.4, decodes to OpenJPEG's output exactly (`tests/reference_fixtures.rs — gray_lossless_jp2`, 2026-12-02).
- `palette.jp2` (a three-column palette of 8, 8 and 10 bits around `gray_lossless.j2k`), `cdef_alpha.jp2` (OpenJPEG's own RGBA file, its alpha marked by a channel definition) and `cdef_order.jp2` (the same image's channel definition rewritten to alpha, blue, green, red) decode to OpenJPEG 2.5.4's output exactly, channel for channel, with the precision and signedness of its PGX files; each reference equals the values computed from the generator's sources (2026-12-08). How they were made is in `tests/fixtures/README.md`. OpenJPEG returns `cdef_order.jp2`'s alpha in place 3 marked as a colour channel, by the departure above; here it is `Opacity`.

## Cross-cutting invariants
- [input-bounded-sizes](../invariant/input-bounded-sizes.md) — `box_content_len` checks each box length against what holds it.

## Blast radius
- [codestream-framing](codestream-framing.md) — IHDR repeats what SIZ says (size, component count, depth); the decoder takes SIZ and does not compare the two. The palette's depth ceiling is the codestream's, `j2k::MAX_PRECISION`.
- [public-api](public-api.md) — `detect_format` matches the JP box type at a fixed offset, assuming the signature box is first and 12 bytes long; `Image::color` and `Component::channel_type` are filled here for a JP2 file.
- [region-decoding](region-decoding.md) — `decode_region` crops the channels `apply` returns, keeping each one's type and the colour specification.
- [allocation-limit](allocation-limit.md) — `apply` charges the channels it makes.
- [byte-io](byte-io.md) — every length here is read big-endian through `SliceReader`.

## Known holes / open
- No colour conversion: a file whose colour specification is sYCC returns its Y, Cb and Cr samples, where `opj_decompress` converts them to RGB; an ICC profile is returned, not applied (maintainer, 2026-12-08).
- An EnumCS of 14 (CIELab, defined in T.801) carries parameters after EnumCS that OpenJPEG reads (`opj_jp2_read_colr`); `ColorSpec::Enumerated` returns 14 without them.
- The Bits Per Component box (`bpcc`) is skipped: each channel's depth comes from the codestream or the palette, which `bpcc` repeats. Resolution (`res`) has a constant only.
- I.5.3.6's "There shall be either exactly one opacity channel, exactly one pre-multiplied opacity channel, or neither associated with a single colour channel" is not checked: an opacity and a pre-multiplied opacity channel for one colour decode.
