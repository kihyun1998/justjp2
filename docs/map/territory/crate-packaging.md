# crate-packaging

## What it is
What is published as the `justjp2` crate and what it says about itself: the manifest, the README, the changelog and the licence files.

## Governing decisions
- The release after 0.1.1 is 0.2.0 and not 0.1.2, since it breaks the API (maintainer, 2026-12-07). For the same reason the one after 0.2.1 is 0.3.0 (maintainer, 2026-12-24), tagged `v0.3.0` at b04004f and published by the release workflow the same day.
- The package carries no tests: they read fixtures that were never packaged (maintainer, 2026-12-07).
- OpenJPEG's notice is not among the licence texts from the release after 0.2.1 on (maintainer, 2026-12-22, #29); the ground is under *Design model*.
- Some choices T.800 leaves open are the same as OpenJPEG's, kept and named in the README (maintainer, 2026-12-22, #29); the list may not be complete. `t1` holds a coefficient doubled, at the midpoint, while it decodes ([block-coding](block-coding.md)); `jp2` gives a channel that a colour channel displaces the place that channel left, and a palette index outside the palette the nearest entry ([jp2-container](jp2-container.md)); `tcd` rounds samples half to even ([tile-pipeline](tile-pipeline.md)). Changing any of the last three changes what `decode` returns; `t1` could hold its coefficients otherwise while it decodes without a change to the public API, as long as `decode_cblk_doubled` still returns them doubled.
- 0.2.1 is the code of 0.2.0 with OpenJPEG's notice, `LICENSE-OPENJPEG`, made from the tag `v0.2.0`, tagged `v0.2.1` at 0e6f474 and published by the release workflow on 2026-12-22, with the licence `(MIT OR Apache-2.0) AND BSD-2-Clause` (maintainer, 2026-12-22; #24). `LICENSE-OPENJPEG` there also names the copyright holders that only the headers of OpenJPEG's source files name (maintainer, 2026-12-22, #29).
- 0.1.0 and 0.1.1 decode no standard file. Both were yanked on 2026-12-07, after 0.2.0 was published and justpdf moved to it (kihyun1998/justpdf 2114e11), as the maintainer had decided; yanking first would have left a new `justjp2 = "0.1"` requirement with nothing to resolve to. crates.io lists both as yanked (read 2026-12-07).

## Design model
Read from the files named under *Code*.
- `Cargo.toml`: version 0.3.0, edition 2021, `rust-version` 1.80, licence `MIT OR Apache-2.0`, dependency `bitflags` 2, no features, no build script. `vendor/` and `tests/` are excluded from the package, and `fuzz/` is left out by cargo, as a package of its own (`cargo package --list`, 2026-12-23), so the published crate carries no tests; they run in the repository and in CI.
- Every module is `pub mod` in `lib.rs`, so each internal function and struct is public API under semantic versioning.
- The changelog follows Keep a Changelog. 0.2.0, 0.2.1 and 0.3.0 are tagged, `v0.2.0`, `v0.2.1` and `v0.3.0` (2026-12-24); 0.1.0 and 0.1.1 never were, so the changelog links nothing for them.
- Licence texts: `LICENSE` (Apache-2.0), `LICENSE-MIT` and `LICENSE.md`, stating the dual licence. OpenJPEG's notice is not among them: the code #23 found to follow OpenJPEG's source was removed (#26) or written again from T.800 (#27, #28), and #29's comparison with OpenJPEG `d33cbecc` found none of it left as a translation. That is not proof of independent writing, and not a legal opinion.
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
- [tile-body-format](tile-body-format.md) — the changelog of 0.1.0 ("Full JPEG 2000 Part 1 encode/decode") describes a conforming codec; the published versions are not one. Tracked: #1. Since #3 the README's Status section and the changelog's Unreleased section say what `decode` reads and that `encode` is withdrawn.
- [ci](ci.md) — `rust-version` is tested there and nowhere else.
- [reference-comparison](reference-comparison.md) — the fixture comparisons run only from the repository; the package carries neither them nor the fixtures.

## Known holes / open
- justpdf ships a wasm binding that depends on this crate (kihyun1998/justpdf#230, 2026-10-06); `rayon` was dropped (maintainer, 2026-12-07), and nothing this crate depends on now starts threads.
- Making every module private would be a breaking change by the letter; who besides justpdf depends on the internals is unknown.
- `roadmap.md` marked all twelve phases done and was deleted after `c407601` (`git show c407601:roadmap.md`). It was a plan written before the code and updated by hand; several notes here record where it and the code differ.
