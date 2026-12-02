# public-api

## What it is
The crate's entry points: `encode`, `decode`, `decode_with_reduce`, `decode_region`, the `Image` / `Component` / `EncodeParams` types, and the JP2-or-J2K detection that routes a decode. Everything a dependent crate calls goes through here; every module is also `pub`, so the internals are reachable too.

## Governing decisions
**None.** No decision record exists in this repo. `docs/agents/thegraph.md` records ITU-T T.800 as the binding source and OpenJPEG as an example (maintainer, 2026-12-02); it names sources and decides no shape of this API.

## Design model
Read from the source and run, 2026-12-02.
- `decode` is `decode_with_reduce(data, 0)`. Detection reads bytes 4..8 for the JP2 signature box type, else bytes 0..2 for SOC (`lib.rs — detect_format`).
- What `decode` reads, and what it refuses with `UnsupportedFeature`, is set in [codestream-framing](codestream-framing.md) for the codestream and in [jp2-container](jp2-container.md) for the JP2 header: today single-tile, single-tile-part, LRCP, default-precinct codestreams, reversible ones returned exactly and irreversible ones reconstructed as T.800 defines them (within 1 of OpenJPEG's output on the 8-bit reference fixtures), and no palette, component mapping or channel definition.
- `decode_with_reduce` with `reduce > 0` returns `UnsupportedFeature`, for J2K and JP2 alike.
- `Image.width` / `height` are taken from the first component, not from the reference grid (`lib.rs — decode_with_reduce`).
- `encode` returns `UnsupportedFeature` whatever its arguments, until a conforming encoder exists (maintainer, 2026-12-02). `EncodeParams` keeps its fields; nothing reads them.
- Input bound: `decode` takes a byte slice of any length; nothing here caps the image size it declares (see [error-model](error-model.md)).

## Code
- `src/lib.rs — encode`, `decode`, `decode_with_reduce`, `decode_region`, `detect_format`, `Image`, `Component`, `EncodeParams`
- `src/types.rs — CodecFormat`
- Tests: `tests/phase11_api.rs`

## Reference behaviour
- The consumer `kihyun1998/justpdf` calls `justjp2::decode` once, in `justpdf-core/src/image/mod.rs` (read at justpdf `f3fb0b7`, 2026-12-02), with `justjp2 = "0.1"` and 0.1.0 in its lock files.
- Standard files failed and this crate's own output was unreadable elsewhere in 0.1.0 and 0.1.1: measured on kihyun1998/justpdf#230 (2026-10-06). Tracked: #1.
- Single-tile reversible OpenJPEG files decode exactly, J2K and JP2, and irreversible ones to within 1 (`tests/reference_fixtures.rs`, 2026-12-02).

## Cross-cutting invariants
**None.**

## Blast radius
- [jp2-container](jp2-container.md), [codestream-framing](codestream-framing.md) — they return `(Vec<Vec<i32>>, Vec<TcdComponent>)` and this layer takes the image size from component 0, which equals the reference grid only without sub-sampling.
- [reduced-resolution-decoding](reduced-resolution-decoding.md) — `reduce > 0` is refused here for JP2 and in `j2k` for J2K.
- [region-decoding](region-decoding.md) — it is built on `decode` and inherits every decode defect.
- [crate-packaging](crate-packaging.md) — the README's Quick Start and API listing restate these signatures.
- [error-model](error-model.md) — callers match on `Jp2Error`; a new failure path changes what they see.

## Known holes / open
- No conforming encoder. Tracked: #1.
- Multi-tile and other codestreams are refused, not decoded. Tracked: #5, #6.
