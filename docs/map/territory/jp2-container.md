# jp2-container

## What it is
The JP2 file format: the box structure that wraps a J2K codestream (signature, file type, JP2 header with image header and colour specification, contiguous codestream).

## Governing decisions
**None.** `docs/agents/thegraph.md` names ITU-T T.800 as binding (maintainer, 2026-12-02); its Annex I is the box format, as the module doc of `jp2_box.rs` says.

## Design model
Read from the source only.
- Writing: `jp2_encode` encodes the codestream first, then writes JP, FTYP (brand and one compatibility entry, both `jp2\040`), JP2H holding IHDR and COLR, then JP2C. The colour space is sRGB for three or more components and greyscale otherwise; no ICC profile, palette, component mapping, channel definition or resolution box is ever written.
- IHDR `bpc` is taken from component 0 only, with the same sign-bit-plus-precision-minus-one packing as SIZ `Ssiz` (see [codestream-framing](codestream-framing.md)).
- Reading: `jp2_decode` requires JP then FTYP first, walks the remaining boxes, parses IHDR and COLR, takes the first JP2C and stops. The parsed IHDR and COLR are discarded (`_ihdr`, `_colr`): every decoded value comes from the codestream.
- Box headers support the 16-byte extended length and length 0 (to end of file) on read; `write_box_header` truncates the total to 32 bits.
- Input bound: box lengths come from the file and bound nothing; a length past the end is caught by `SliceReader`, a length below the header size is not (see [error-model](error-model.md)).

## Code
- `src/jp2.rs — jp2_encode`, `jp2_decode`
- `src/jp2_box.rs — read_box_header`, `write_box_header`, `write_box_header_xl`, `IhdrBox`, `read_ihdr`, `write_ihdr`, `ColrBox`, `read_colr`, `write_colr`, the `JP2_*` and `CS_*` constants
- Tests: `tests/phase10_jp2.rs`

## Reference behaviour
**None.** No box written here was compared against a reference reader in this repo. kihyun1998/justpdf#230 (2026-10-06) reports `.jp2` files failing with the tile-body error, which is past this layer: box parsing let them through.

## Cross-cutting invariants
**None.**

## Blast radius
- [codestream-framing](codestream-framing.md) — IHDR repeats what SIZ says (size, component count, depth); a change to how SIZ is built that this file does not follow writes a self-contradicting file.
- [public-api](public-api.md) — `detect_format` matches the JP box type at a fixed offset, assuming the signature box is first and 12 bytes long.
- [byte-io](byte-io.md) — every length here is read big-endian through `SliceReader`.

## Known holes / open
- Colour information is not surfaced: a decoded `Image` has no colour space, and an ICC profile read by `read_colr` is dropped. `types.rs — ColorSpace` exists and nothing uses it (grep, 2026-12-02).
- Palette (`PCLR`), component mapping (`CMAP`), channel definition (`CDEF`) and resolution (`RES`) have constants only; the roadmap's Step 10.2 lists them as part of the JP2 codec.
- IHDR `bpc` cannot express components of differing depth (the 255 value and a BPCC box are not written).
- `jp2_decode` has no reduce parameter (see [reduced-resolution-decoding](reduced-resolution-decoding.md)).
