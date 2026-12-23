# error-model

## What it is
How failure is reported: the `Jp2Error` enum and the `Result` alias, and the line between an error returned and a panic.

## Governing decisions
- A `reduce` above a tile's decomposition levels is `InvalidData`, though it is the caller's argument that the file cannot satisfy (maintainer, 2026-12-02).
- Decisions of other notes that set an error's kind: a quantization style that does not fit the transform ([codestream-framing](codestream-framing.md)), and passing the allocation limit ([allocation-limit](allocation-limit.md)).

## Design model
Read from the source only.
- `Jp2Error` is `#[non_exhaustive]` and has eight variants: `Io`, `InvalidMarker`, `InvalidData`, `UnsupportedFeature`, `BufferTooSmall`, `OutOfBounds`, `InvalidState` and `LimitExceeded { limit, needed }` (#7). It implements `Display`, `Error` and `From<std::io::Error>`, and is `Send + Sync` (`tests/phase0_error.rs`).
- Byte-level reads are checked: `SliceReader` returns an error past the end (see [byte-io](byte-io.md)).
- The decoder answers a codestream it does not read yet with `UnsupportedFeature` and one that breaks T.800 with `InvalidData`; [codestream-framing](codestream-framing.md) draws that line. `InvalidData` also answers a caller's argument the file cannot satisfy: a `reduce` above a tile's decomposition levels (see [reduced-resolution-decoding](reduced-resolution-decoding.md)), and a `decode_region` rectangle outside the image, as an empty one is too (see [region-decoding](region-decoding.md)). A QCD quantization style that T.800 Tables A.29 and A.30 do not pair with the wavelet transform is `InvalidData`, the 5/3 with style 1 or 2 included. `OutOfBounds` comes from data that ends early (the bit reader, `SliceReader`), except a POC tile's body, or its packed packet headers, that end between two packets, which B.12.3 allows, and packed packet headers that end between two packets of a tile without POC, which are `InvalidData` (see [tile-body-format](tile-body-format.md)).
- Above the byte level, every size and count taken from the input is checked where it is read, against T.800's range or against what holds it (#6; [input-bounded-sizes](../invariant/input-bounded-sizes.md)): a JP2 box length below its header or past its container (`jp2::box_content_len`), SIZ's component count above 16 384 and a first tile that ends before the image offset (B-4) (`j2k::check_main_header`), each COD, the main header's and each tile-part's, where it is read (`j2k::check_coding`), a QCC, COC or RGN for a component the image lacks (`j2k::keep_for_component`) or repeated in one header (`PerComponent::sort`, once the header is read), each COC and RGN, the main header's and each tile's (`j2k::check_per_component`), each POC change where its POC is read (`j2k::check_poc`), a second POC in one header and a POC in a later tile-part of a tile whose first has none (`j2k::read_main_header`, `read_tile_parts`), and, in a tile without POC, a packet count above its body's byte count, or above its packed headers' byte count where PPM or PPT carry them, before any precinct is allocated (`tcd::decode_tile`). `tests/malformed_input.rs` feeds every `.j2k` and `.jp2` fixture to `decode` cut at every length through the header and every 29th byte after, and with each header byte set to 0x00, 0x04, 0xFF and its value XOR 0x80 and every 31st body byte XORed with 0x80, about 25 700 variants: none panics (2026-12-03). Without the box length check four of them panic; the variants first had no 0x04, made no box length below 8, and let that mutation survive.
- Allocation is limited: a decode charges every buffer whose size the headers set to a `budget::Budget` before it allocates it, and past the caller's limit, or `DEFAULT_LIMIT` = 2^33 bytes for `decode` and `decode_with_reduce`, it returns `LimitExceeded`, carrying the limit and the bytes the decode had counted with the refused allocation (#7). Before #7 a fixed cap, `j2k::MAX_SAMPLES` = 2^28 samples, was refused with `UnsupportedFeature`; the default is derived to take what that cap took at 4×4 code-blocks, and why `LimitExceeded` is its own kind is there too. What is counted, what is not, and the measurements are in [allocation-limit](allocation-limit.md). Below the limit, memory grows with the declared image, not with the input: a stream of a few hundred bytes can declare an image just under it.
- What the limit does not count is the input and three copies of it made once at their exact size, one byte per input byte: the joined PPM segments, a JP2 file's ICC profile and the block decoder's segment copy (#17; [allocation-limit](allocation-limit.md)). Everything a decode builds from the input, and every copy of input bytes that grows as it is read, is charged ([input-bounded-sizes](../invariant/input-bounded-sizes.md)). Before #17 the markers kept, the copies and the JP2 header's boxes were left to the input's length: a QCC in every tile-part of 16 384 components allocated 39.7 bytes per added input byte at its peak, which the decode also charged for each tile, and 5.33 per added input byte outside the limit (`tile_part_qcc_markers_allocate_in_proportion_to_the_input`, 2026-12-09, at bb26e0e, and a probe test, not kept; 37.5 on 2026-12-08 with #11, and 35.4 on 2026-12-07, before #11 gave each component its own coding record); it now allocates nothing past the count per added input byte (`tile_part_qcc_markers_are_counted`).
- The crate contains no `unsafe` (grep over `src/`, 2026-12-02), so a panic is the worst outcome, not memory unsafety.

## Code
- `src/error.rs — Jp2Error`, `Result`
- `src/error.rs — Jp2Error::LimitExceeded`; `src/budget.rs — Budget`
- `src/j2k.rs — check_main_header`; `src/tcd.rs — decode_tile`; `src/jp2.rs — box_content_len`
- Tests: `tests/phase0_error.rs`, `tests/malformed_input.rs`, `tests/allocation_bound.rs`

## Reference behaviour
**None.**

## Cross-cutting invariants
- [input-bounded-sizes](../invariant/input-bounded-sizes.md) — what each size read from the input is checked against, and what bounds each allocation.
- [bounded-work](../invariant/bounded-work.md) — what bounds the time a decode takes.

## Blast radius
- [fuzzing](fuzzing.md) — a panic fails its targets; an error returned, of any kind, does not.
- [public-api](public-api.md) — `Jp2Error` is re-exported and `#[non_exhaustive]`: adding a variant no longer breaks a caller's `match`, renaming or removing one does.
- [allocation-limit](allocation-limit.md) — what `LimitExceeded` is raised on.
- [htj2k-stub](htj2k-stub.md) — `ht_decode_cblk` returns `Result<_, String>`, outside this enum.

## Known holes / open
- Time is bounded through the limit only where [bounded-work](../invariant/bounded-work.md) holds; it lists the sites known not to hold it, none since #28, and says which stages count no work. A tile's work also grows with components × resolutions where a component is empty in that tile, and a codestream may name 65 535 tiles and 16 384 components; since #7 the records each tile builds are charged again for every tile, so the limit stops such a stream once their total passes it: a stream of 1 024 components of 33 resolutions in 16 tiles counts 144 MB from 37 KB of input (`the_records_of_every_component_resolution_and_precinct_are_counted`, 2026-12-22). A POC of 65 535 bytes carries 9 361 volumes, and one is allowed in the main header and in every tile-part header (see [packet-order](packet-order.md)).
- `tests/malformed_input.rs` covers variants of the fixtures. Other inputs are searched for every day by the two targets of [fuzzing](fuzzing.md), which says what they do not reach.
- `tests/phase9_j2k.rs` also cuts the tile data of one fixture at every length and patches its header fields, and each gives an error.
