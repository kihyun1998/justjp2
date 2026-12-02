# public-api

## What it is
The crate's entry points: `encode`, `decode`, `decode_with_reduce`, `decode_region`, the `Image` / `Component` / `EncodeParams` types, and the JP2-or-J2K detection that routes a decode. Everything a dependent crate calls goes through here; every module is also `pub`, so the internals are reachable too.

## Governing decisions
**None.** No decision record exists in this repo. `docs/agents/thegraph.md` records ITU-T T.800 as the binding source and OpenJPEG as an example (maintainer, 2026-12-02); it names sources and decides no shape of this API.

## Design model
Read from the source only; no record states these.
- `decode` is `decode_with_reduce(data, 0)`. Detection reads bytes 4..8 for the JP2 signature box type, else bytes 0..2 for SOC (`lib.rs — detect_format`).
- `Image.width` / `height` are taken from the first component, not from the reference grid (`lib.rs — decode_with_reduce`).
- `encode` always produces one tile, one layer, LRCP, and turns the colour transform on whenever there are three or more components (`use_mct = components.len() >= 3`). `EncodeParams` has no tile size, layer count, rate or progression field.
- `EncodeParams.lossless` selects 5/3 + RCT against 9/7 + ICT and nothing else: no quantization runs in either mode (see [quantization](quantization.md)).
- Input bound: `decode` takes a byte slice of any length; nothing here caps the image size it declares (see [error-model](error-model.md)).

## Code
- `src/lib.rs — encode`, `decode`, `decode_with_reduce`, `decode_region`, `detect_format`, `Image`, `Component`, `EncodeParams`
- `src/types.rs — CodecFormat`
- Tests: `tests/phase11_api.rs`

## Reference behaviour
- The consumer `kihyun1998/justpdf` calls `justjp2::decode` once, in `justpdf-core/src/image/mod.rs` (read at justpdf `f3fb0b7`, 2026-12-02), with `justjp2 = "0.1"` and 0.1.0 in its lock files.
- Standard files fail and this crate's own output is unreadable elsewhere: measured on kihyun1998/justpdf#230 (2026-10-06). Tracked: #1.

## Cross-cutting invariants
**None.**

## Blast radius
- [jp2-container](jp2-container.md), [codestream-framing](codestream-framing.md) — they return `(Vec<Vec<i32>>, Vec<TcdComponent>)` and this layer assumes every component has the reference-grid size.
- [reduced-resolution-decoding](reduced-resolution-decoding.md) — `reduce` is accepted here for both formats and honoured for one.
- [region-decoding](region-decoding.md) — it is built on `decode` and inherits every decode defect.
- [crate-packaging](crate-packaging.md) — the README's Quick Start and API listing restate these signatures.
- [error-model](error-model.md) — callers match on `Jp2Error`; a new failure path changes what they see.

## Known holes / open
- `decode_with_reduce` ignores `reduce` for JP2 input: both arms of the `CodecFormat::Jp2` branch call `jp2::jp2_decode`.
- A decoded "lossless" image is not bit-exact; the tests accept an error of 2 (gray) and 5 (RGB) (`tests/phase11_api.rs — lossless_roundtrip_gray`, `lossless_roundtrip_rgb`). Cause in [block-coding](block-coding.md).
- `encode` reads each component's `data` without checking its length against `width * height`.
