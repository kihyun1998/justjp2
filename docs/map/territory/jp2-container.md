# jp2-container

## What it is
The JP2 file format: the box structure that wraps a J2K codestream (signature, file type, JP2 header with image header and colour specification, contiguous codestream).

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02); its Annex I is the box format, as the module doc of `jp2_box.rs` says. A JP2 header carrying a palette, component mapping or channel definition is refused rather than decoded without it (maintainer, 2026-12-02, at #3's review).

## Design model
Read from the source and run, 2026-12-02.
- There is no JP2 writer. The box writers in `jp2_box.rs` remain, used by tests.
- Reading: `jp2_codestream` requires JP then FTYP first, walks the remaining boxes, parses IHDR and COLR, refuses PCLR, CMAP and CDEF with `UnsupportedFeature` naming the box, skips any other sub-box, takes the first JP2C and stops, returning its contents. `jp2_decode_with_reduce` hands them to the J2K decoder with a `reduce`; `jp2_decode` is it with `reduce` 0, and `lib::decode_with_reduce` calls it for a JP2 file, so JP2 decoding has one path. The parsed IHDR and COLR are discarded (`_ihdr`, `_colr`): every decoded value comes from the codestream.
- Box headers support the 16-byte extended length and length 0 (to end of file) on read; `write_box_header` truncates the total to 32 bits.
- Input bound: a box length below its header, or reaching past what holds it (the file for a top-level box, the JP2 header box for a sub-box), is `InvalidData` (`jp2::box_content_len`, #6); a length of 0 runs the box to the end of what holds it (T.800 I.4).

## Code
- `src/jp2.rs — jp2_decode`, `jp2_decode_with_reduce`, `jp2_codestream`, `box_content_len`
- `src/jp2_box.rs — read_box_header`, `write_box_header`, `write_box_header_xl`, `IhdrBox`, `read_ihdr`, `write_ihdr`, `ColrBox`, `read_colr`, `write_colr`, the `JP2_*` and `CS_*` constants
- Tests: `tests/phase10_jp2.rs` (`box_lengths_shorter_than_the_header_or_past_the_container_are_invalid`)

## Reference behaviour
- `tests/fixtures/gray_lossless.jp2`, written by OpenJPEG 2.5.4, decodes to OpenJPEG's output exactly (`tests/reference_fixtures.rs — gray_lossless_jp2`, 2026-12-02).
- The same file with a `pclr`, `cmap` or `cdef` box added to its JP2 header is refused; before the refusal, a palette file decoded to its palette indices with no error, where OpenJPEG applies the palette (`jp2.c — opj_jp2_apply_pclr`) (`tests/phase10_jp2.rs — palette_and_channel_boxes_are_refused`, 2026-12-02).

## Cross-cutting invariants
- [input-bounded-sizes](../invariant/input-bounded-sizes.md) — `box_content_len` checks each box length against what holds it.

## Blast radius
- [codestream-framing](codestream-framing.md) — IHDR repeats what SIZ says (size, component count, depth); the decoder takes SIZ and does not compare the two.
- [public-api](public-api.md) — `detect_format` matches the JP box type at a fixed offset, assuming the signature box is first and 12 bytes long.
- [byte-io](byte-io.md) — every length here is read big-endian through `SliceReader`.

## Known holes / open
- Colour information is not surfaced: a decoded `Image` has no colour space, and an ICC profile read by `read_colr` is dropped. `types.rs — ColorSpace` exists and nothing uses it (grep, 2026-12-02). So a file whose COLR says sYCC returns its Y, Cb and Cr samples, where OpenJPEG's decoder converts them to RGB; `opj_compress` writes sYCC for an RGB image coded with `-mct 0` (measured at #3's review, 2026-12-02). Whether to refuse such files, as palettes are, is not decided.
- Palette (`PCLR`), component mapping (`CMAP`) and channel definition (`CDEF`) are refused, not applied; resolution (`RES`) has a constant only. The roadmap's Step 10.2 listed them as part of the JP2 codec; no issue names them.
