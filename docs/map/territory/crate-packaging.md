# crate-packaging

## What it is
What is published as the `justjp2` crate and what it says about itself: the manifest, the README, the changelog and the licence files.

## Governing decisions
**None.**

## Design model
Read from the files named under *Code*.
- `Cargo.toml`: version 0.1.1, edition 2021, `rust-version` 1.80, licence `MIT OR Apache-2.0`, dependencies `bitflags` 2 and `rayon` 1, no features, no build script. `vendor/` and `tests/fixtures/` are excluded from the package.
- Every module is `pub mod` in `lib.rs`, so each internal function and struct is public API under semantic versioning.
- The changelog follows Keep a Changelog and links compare URLs for `v0.1.0` and `v0.1.1`; the local repository has no tags (`git tag`, 2026-12-02).
- Licence texts: `LICENSE` (Apache-2.0), `LICENSE-MIT`, and `LICENSE.md` stating the dual licence.
- 0.1.0 is on crates.io: justpdf's lock files resolve it from the registry (read at justpdf `f3fb0b7`, 2026-12-02). kihyun1998/justpdf#230 (2026-10-06) names 0.1.1 as the latest.

## Code
- `Cargo.toml`, `Cargo.lock`, `README.md`, `CHANGELOG.md`, `LICENSE`, `LICENSE-MIT`, `LICENSE.md`
- `src/lib.rs` — the `pub mod` list

## Reference behaviour
**None.**

## Cross-cutting invariants
**None.**

## Blast radius
- [public-api](public-api.md) — the README's Quick Start and API section restate signatures and defaults by hand.
- [tile-body-format](tile-body-format.md) — the README ("Encode/Decode JP2 file format and raw J2K codestreams", "following ITU-T T.800") and the changelog ("Full JPEG 2000 Part 1 encode/decode") describe a conforming codec; the published versions are not one. Tracked: #1.
- [ci](ci.md) — `rust-version` is tested there and nowhere else.
- [parallel-tile-encoding](parallel-tile-encoding.md) — `rayon` is not optional.
- [reference-comparison](reference-comparison.md) — excluding the fixtures leaves `tests/phase11_compat.rs` and `tests/reference_fixtures.rs` in the package unable to run.

## Known holes / open
- The README's License section says "Apache-2.0"; the manifest and `LICENSE.md` say `MIT OR Apache-2.0`.
- The README's feature list includes lossless compression, reduced-resolution decoding and region-of-interest decoding; see [block-coding](block-coding.md), [reduced-resolution-decoding](reduced-resolution-decoding.md) and [region-decoding](region-decoding.md) for what each does today.
- Making every module private would be a breaking change by the letter; who besides justpdf depends on the internals is unknown.
- `roadmap.md` marked all twelve phases done and was deleted after `c407601` (`git show c407601:roadmap.md`). It was a plan written before the code and updated by hand; several notes here record where it and the code differ.
