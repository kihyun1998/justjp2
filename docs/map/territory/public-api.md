# public-api

## What it is
The crate's entry points: `encode`, `decode`, `decode_with_reduce`, `decode_region`, the `Image` / `Component` / `EncodeParams` types, and the JP2-or-J2K detection that routes a decode. Everything a dependent crate calls goes through here; every module is also `pub`, so the internals are reachable too.

## Governing decisions
**None.** No decision record exists in this repo. `docs/agents/thegraph.md` records ITU-T T.800 as the binding source and OpenJPEG as an example (maintainer, 2026-12-02); it names sources and decides no shape of this API.

## Design model
Read from the source and run, 2026-12-02.
- `decode` is `decode_with_reduce(data, 0)`. Detection reads bytes 4..8 for the JP2 signature box type, else bytes 0..2 for SOC (`lib.rs — detect_format`).
- What `decode` reads, and what it refuses with `UnsupportedFeature`, is set in [codestream-framing](codestream-framing.md) for the codestream and in [jp2-container](jp2-container.md) for the JP2 header.
- `decode_with_reduce` returns each component at resolution `NL − reduce`, for J2K and JP2 alike; a `reduce` above a tile's levels is `InvalidData` (see [reduced-resolution-decoding](reduced-resolution-decoding.md)).
- `decode_with_reduce` returns the `Image` that `j2k::j2k_decode_with_reduce` builds, for J2K and JP2 alike. `Image.x0`, `y0`, `width` and `height` are the image area on the reference grid (B.2): (XOsiz, YOsiz) and `Xsiz − XOsiz` × `Ysiz − YOsiz`, each edge divided by `2^reduce` with rounding up. Each `Component` carries its first sample's position on its own grid (`x0` = `ceil(XOsiz / XRsiz)`, B-1), its size, `dx`, `dy`, and the precision and signedness SIZ declares for it; a sub-sampled component is returned at its own size, not upsampled (#6, 2026-12-03). Before #6 `width` and `height` were component 0's; the two differ only when component 0 is sub-sampled.
- Why `x0` and `y0` were added: with an image offset or sub-sampling, a caller cannot place a component on the image without the image's corner and the component's first sample; T.800 B-1 defines both, and OpenJPEG's `opj_image_t` and `opj_image_comp_t` carry them too. Proposed with #6 (2026-12-03) and accepted by the maintainer (2026-12-07), with `width`/`height` as the image area, `j2k_decode*` and `jp2_decode*` returning `Image`, `tcd::TcdComponent` removed, `j2k::MAX_SAMPLES` public and `decode_region` taking the decoded image's pixel coordinates; adding a field breaks a caller that builds `Image` or `Component` with a struct literal, which `kihyun1998/justpdf` does not (it reads `width`, `height` and each component's `data`, justpdf `945ec99`, `justpdf-core/src/image/mod.rs`, read 2026-12-03).
- `encode` returns `UnsupportedFeature` whatever its arguments, until a conforming encoder exists (maintainer, 2026-12-02). `EncodeParams` keeps its fields; nothing reads them.
- Input bound: `decode` takes a byte slice of any length; the image it declares is capped at `j2k::MAX_SAMPLES` samples (see [error-model](error-model.md)).

## Code
- `src/lib.rs — encode`, `decode`, `decode_with_reduce`, `decode_region`, `detect_format`, `Image`, `Component`, `EncodeParams`
- `src/types.rs — CodecFormat`
- Tests: `tests/phase11_api.rs`

## Reference behaviour
- The consumer `kihyun1998/justpdf` calls `justjp2::decode` once, in `justpdf-core/src/image/mod.rs` (read at justpdf `f3fb0b7`, 2026-12-02), with `justjp2 = "0.1"` and 0.1.0 in its lock files.
- Standard files failed and this crate's own output was unreadable elsewhere in 0.1.0 and 0.1.1: measured on kihyun1998/justpdf#230 (2026-10-06). Tracked: #1.
- Reversible OpenJPEG files decode exactly, J2K and JP2, and irreversible ones to within 1, at full and reduced resolution (`tests/reference_fixtures.rs`, 2026-12-02).

## Cross-cutting invariants
**None.**

## Blast radius
- [jp2-container](jp2-container.md), [codestream-framing](codestream-framing.md) — `jp2::jp2_decode_with_reduce` and `j2k::j2k_decode_with_reduce` return the `Image` this layer hands back; its fields are filled there.
- [reduced-resolution-decoding](reduced-resolution-decoding.md) — `decode_with_reduce` hands `reduce` to `jp2::jp2_decode_with_reduce` or `j2k::j2k_decode_with_reduce`; what a reduced image is, and when `reduce` is refused, is set there.
- [region-decoding](region-decoding.md) — it is built on `decode` and inherits every decode defect.
- [crate-packaging](crate-packaging.md) — the README's Quick Start and API listing restate these signatures.
- [error-model](error-model.md) — callers match on `Jp2Error`; a new failure path changes what they see.

## Known holes / open
- No conforming encoder. Tracked: #1.
- POC, COC, RGN and PPM/PPT are refused, and no issue names them.
- A caller that interleaves components, as `kihyun1998/justpdf` does, gets a sub-sampled component's samples at their own size and has to upsample them; this crate does not (#6's scope as the maintainer confirmed it, 2026-12-02).
