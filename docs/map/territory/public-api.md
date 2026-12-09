# public-api

## What it is
The crate's entry points: `encode`, `decode`, `decode_with_reduce`, `decode_with_limit`, `decode_with_reduce_and_limit`, `decode_region`, `DEFAULT_LIMIT`, the `Image` / `Component` / `EncodeParams` types, and the JP2-or-J2K detection that routes a decode. Everything a dependent crate calls goes through here; every module is also `pub`, so the internals are reachable too.

## Governing decisions
**None.** No decision record exists in this repo. `docs/agents/thegraph.md` records ITU-T T.800 as the binding source and OpenJPEG as an example (maintainer, 2026-12-02); it names sources and decides no shape of this API.

## Design model
Read from the source and run, 2026-12-02.
- `decode` is `decode_with_reduce(data, 0)`, `decode_with_reduce` is `decode_with_reduce_and_limit(data, reduce, DEFAULT_LIMIT)` and `decode_with_limit` is `decode_with_reduce_and_limit(data, 0, limit)`: one path, which decodes a JP2 file with `jp2::jp2_decode_with_budget` (#14; its codestream through `j2k::j2k_decode_with_budget`, then its JP2 header applied) and a codestream with `j2k::j2k_decode_with_budget` (#7). Detection reads bytes 4..8 for the JP2 signature box type, else bytes 0..2 for SOC (`lib.rs — detect_format`).
- What `decode` reads, and what it refuses with `UnsupportedFeature`, is set in [codestream-framing](codestream-framing.md) for the codestream and in [jp2-container](jp2-container.md) for the JP2 header.
- `decode_with_reduce` returns each component at resolution `NL − reduce`, for J2K and JP2 alike; a `reduce` above a tile's levels is `InvalidData` (see [reduced-resolution-decoding](reduced-resolution-decoding.md)).
- `decode_with_reduce` returns the `Image` that `j2k::j2k_decode_with_budget` builds for a codestream, and for a JP2 file that image as `jp2::Jp2File::apply` returns it: its channels, which a palette gives the depth and signedness of their column (#14). `Image.x0`, `y0`, `width` and `height` are the image area on the reference grid (B.2): (XOsiz, YOsiz) and `Xsiz − XOsiz` × `Ysiz − YOsiz`, each edge divided by `2^reduce` with rounding up. Each `Component` carries its first sample's position on its own grid (`x0` = `ceil(XOsiz / XRsiz)`, B-1), its size, `dx`, `dy`, and the precision and signedness SIZ declares for it, or a palette column's; a sub-sampled component is returned at its own size, not upsampled (#6, 2026-12-03). Before #6 `width` and `height` were component 0's; the two differ only when component 0 is sub-sampled.
- Why `x0` and `y0` were added: with an image offset or sub-sampling, a caller cannot place a component on the image without the image's corner and the component's first sample; T.800 B-1 defines both, and OpenJPEG's `opj_image_t` and `opj_image_comp_t` carry them too. Proposed with #6 (2026-12-03) and accepted by the maintainer (2026-12-07), with `width`/`height` as the image area, `j2k_decode*` and `jp2_decode*` returning `Image`, `tcd::TcdComponent` removed, `j2k::MAX_SAMPLES` public and `decode_region` taking the decoded image's pixel coordinates; adding a field breaks a caller that builds `Image` or `Component` with a struct literal, which `kihyun1998/justpdf` does not (it reads `width`, `height` and each component's `data`, justpdf `945ec99`, `justpdf-core/src/image/mod.rs`, read 2026-12-03).
- `Image::color` and `Component::channel_type` (#14, 2026-12-08): a JP2 file's first colour specification, as `ColorSpec::Enumerated(EnumCS)` or `ColorSpec::Icc(profile)`, `None` for a codestream; and each channel's `ChannelType` (`Color`, `Opacity`, `PremultipliedOpacity`, `Unspecified`), `Unspecified` for every component of a codestream. For a JP2 file `components` are its channels, after the palette, component mapping and channel definition ([jp2-container](jp2-container.md)). `kihyun1998/justpdf#230` needs the colour space to take one from the codestream where a PDF image has no `/ColorSpace`. `ColorSpec` keeps the method in its variant and the raw EnumCS, so values T.800 reserves and T.801 defines (12 CMYK, 24 e-sYCC, which OpenJPEG maps) reach the caller; the channel type follows T.800 Table I.16, OpenJPEG's `opj_image_comp_t::alpha` holding the same Typ. Both fields break a caller that builds `Image` or `Component` with a struct literal; `kihyun1998/justpdf` reads `Image`, `Component` and `decode_with_limit` (justpdf `2114e11`) and builds neither. The maintainer confirmed `Image::color: Option<ColorSpec>` and `ChannelType` and renamed `Component::channel` to `channel_type`, since `channel` reads as an index (check-it's question on #14, 2026-12-08).
- `jp2::jp2_read` returns a `Jp2File` whose fields are private, its codestream read through `Jp2File::codestream`, so that `Jp2File::apply` is only ever handed a header `jp2_read` has checked; the palette, mapping and channel description types are private to `jp2` (maintainer, check-it's question on #14, 2026-12-08). `apply` takes the file by value and moves its colour specification into the image, so an ICC profile is not copied, as OpenJPEG 2.5.4 hands it to its image without a copy (`jp2.c — opj_jp2_read_header`); this breaks a caller that applies one file twice (maintainer, check-it's question on #17, 2026-12-09). `types::ColorSpace`, which nothing used, is removed with #14, `ColorSpec` being the colour type (same answer).
- `encode` returns `UnsupportedFeature` whatever its arguments, until a conforming encoder exists (maintainer, 2026-12-02). `EncodeParams` keeps its fields; nothing reads them.
- Input bound: `decode` takes a byte slice of any length; what it allocates is limited to `limit` bytes, `DEFAULT_LIMIT` = 2^33 for `decode` and `decode_with_reduce`, counted as [allocation-limit](allocation-limit.md) says. The names `decode_with_limit` and `decode_with_reduce_and_limit` follow justbig2's `decode_with_limit` and `decode_embedded_with_globals_and_limit` (#7, 2026-12-07); `j2k::MAX_SAMPLES` of #6 is removed. A caller that matches on `Jp2Error` needs a wildcard arm.

## Code
- `src/lib.rs — encode`, `decode`, `decode_with_reduce`, `decode_with_limit`, `decode_with_reduce_and_limit`, `DEFAULT_LIMIT`, `decode_region`, `detect_format`, `Image`, `Component`, `ColorSpec`, `ChannelType`, `EncodeParams`
- `src/types.rs — CodecFormat`
- Tests: `tests/phase11_api.rs`, `tests/allocation_bound.rs`

## Reference behaviour
- The consumer `kihyun1998/justpdf` calls `justjp2::decode` once, in `justpdf-core/src/image/mod.rs` (read at justpdf `f3fb0b7`, 2026-12-02), with `justjp2 = "0.1"` and 0.1.0 in its lock files.
- Standard files failed and this crate's own output was unreadable elsewhere in 0.1.0 and 0.1.1: measured on kihyun1998/justpdf#230 (2026-10-06). Tracked: #1.
- Reversible OpenJPEG files decode exactly, J2K and JP2, and irreversible ones to within 1, at full and reduced resolution (`tests/reference_fixtures.rs`, 2026-12-02).

## Cross-cutting invariants
**None.**

## Blast radius
- [jp2-container](jp2-container.md), [codestream-framing](codestream-framing.md) — `j2k::j2k_decode_with_budget` builds the `Image` this layer hands back, from a J2K codestream or a JP2 file's codestream as `jp2::jp2_read` finds it, and `jp2::Jp2File::apply` makes a JP2 file's channels and sets `color` and each `channel_type`.
- [reduced-resolution-decoding](reduced-resolution-decoding.md) — `decode_with_reduce` hands `reduce` to `j2k::j2k_decode_with_budget` through `decode_with_reduce_and_limit`; what a reduced image is, and when `reduce` is refused, is set there.
- [region-decoding](region-decoding.md) — it is built on `decode` and inherits every decode defect.
- [crate-packaging](crate-packaging.md) — the README's Quick Start and API listing restate these signatures.
- [error-model](error-model.md) — callers match on `Jp2Error`; a new failure path changes what they see.
- [allocation-limit](allocation-limit.md) — what the limit counts and what `DEFAULT_LIMIT` takes.

## Known holes / open
- No conforming encoder. Tracked: #1.
- `decode_region` has no limit-taking form; it decodes under `DEFAULT_LIMIT`.
- A caller that interleaves components, as `kihyun1998/justpdf` does, gets a sub-sampled component's samples at their own size and has to upsample them; this crate does not (#6's scope as the maintainer confirmed it, 2026-12-02).
